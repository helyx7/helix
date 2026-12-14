//! Sync errors in plain French (#28). The engine stores the raw error text of a
//! failed sync; this module turns it, at read time, into a message a person can
//! act on. Existing rows benefit without a migration. The raw text is kept as
//! `detail` for the collapsed « Détail technique »: [`explain`] masks every URL
//! in it with [`crate::mask::mask_urls`] (host only: no credentials, path,
//! query or fragment), so callers may pass stored text as it is.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Friendly {
    /// Stable id of the case (tests, styling): `config`, `unreachable`, `http_auth`...
    pub code: &'static str,
    /// What happened, one short sentence.
    pub message: String,
    /// What to do next.
    pub action: String,
    /// The raw error text, masked. Secondary: shown collapsed.
    pub detail: String,
}

/// `needle` as a whole word: not glued to letters, digits, `-`, `_` or `.`
/// (so « dns » does not match a host hint like `dns.google/…`).
fn word(lower: &str, needle: &str) -> bool {
    let bytes = lower.as_bytes();
    lower.match_indices(needle).any(|(i, _)| {
        let glued = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        let before = i > 0 && glued(bytes[i - 1]);
        let after = bytes.get(i + needle.len()).is_some_and(|&b| glued(b));
        !before && !after
    })
}

/// The status number of « le flux ICS a répondu 404 Not Found ».
fn http_status(lower: &str) -> Option<u16> {
    let rest = lower.split("a répondu").nth(1)?;
    rest.split_whitespace().next()?.parse().ok()
}

fn make(code: &'static str, message: &str, action: &str, raw: &str) -> Friendly {
    Friendly {
        code,
        message: message.to_string(),
        action: action.to_string(),
        detail: raw.to_string(),
    }
}

/// Explain a stored sync error. Unknown text gets a generic message and keeps its detail.
pub fn explain(raw: &str) -> Friendly {
    let masked = crate::mask::mask_urls(raw);
    let raw = masked.as_str();
    let lower = raw.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|n| lower.contains(n));

    if has(&[
        "parsing ics source config",
        "parsing local source config",
        "is not implemented yet",
    ]) {
        return make(
            "config",
            "La configuration de cette source est illisible.",
            "Retire la source, puis ajoute-la de nouveau.",
            raw,
        );
    }
    if has(&["adresse locale ou privée refusée", "allow_private_ics"]) {
        return make(
            "private_address",
            "Cette adresse pointe vers un réseau privé : Helvyx la refuse par sécurité.",
            "Utilise le lien public du calendrier, ou autorise les adresses privées avec allow_private_ics = true dans config.toml.",
            raw,
        );
    }
    if has(&["adresse du flux ics invalide", "adresse invalide"]) {
        return make(
            "bad_url",
            "L’adresse du calendrier n’est pas valide.",
            "Copie de nouveau le lien ICS depuis Moodle ou Outlook, et remplace la source.",
            raw,
        );
    }
    if has(&["a répondu"]) {
        let status = http_status(&lower).unwrap_or(0);
        return match status {
            401 | 403 => make(
                "http_auth",
                &format!("Le calendrier refuse l’accès (HTTP {status})."),
                "Le lien a sans doute expiré ou été révoqué : génère un nouveau lien ICS et remplace la source.",
                raw,
            ),
            404 | 410 => make(
                "http_not_found",
                &format!("Le calendrier est introuvable (HTTP {status})."),
                "Vérifie le lien ICS : recopie-le depuis le service d’origine si besoin.",
                raw,
            ),
            429 => make(
                "http_busy",
                "Le service du calendrier demande d’attendre (trop de requêtes).",
                "Rien à faire : Helvyx réessaie à la prochaine synchro. Espace les synchros si ça revient.",
                raw,
            ),
            500..=599 => make(
                "http_server",
                &format!("Le service du calendrier a un problème (HTTP {status})."),
                "Ce n’est pas chez toi : Helvyx réessaie à la prochaine synchro.",
                raw,
            ),
            _ => make(
                "http_other",
                &format!("Réponse inattendue du calendrier (HTTP {status})."),
                "Vérifie le lien ICS, puis relance la synchro.",
                raw,
            ),
        };
    }
    if has(&["trop volumineux"]) {
        return make(
            "too_big",
            "Le calendrier est trop gros pour être lu (plus de 20 Mo).",
            "Exporte une période plus courte, ou un seul agenda.",
            raw,
        );
    }
    if has(&["délai dépassé", "timed out"]) || word(&lower, "timeout") {
        return make(
            "timeout",
            "Le calendrier ne répond pas assez vite.",
            "Vérifie la connexion du serveur ; Helvyx réessaie à la prochaine synchro.",
            raw,
        );
    }
    if has(&["redirection refusée", "too many redirects"]) {
        return make(
            "redirect",
            "Le calendrier renvoie vers un autre site : Helvyx refuse par sécurité.",
            "Utilise le lien final du calendrier, sans redirection vers un autre domaine.",
            raw,
        );
    }
    if has(&[
        "connexion impossible",
        "injoignable",
        "erreur réseau",
        "failed to lookup",
        "name or service not known",
        "connection refused",
    ]) || word(&lower, "dns")
    {
        return make(
            "unreachable",
            "Impossible de joindre le serveur du calendrier.",
            "Vérifie la connexion internet du serveur (réseau, DNS, Tailscale) et l’adresse du lien.",
            raw,
        );
    }
    if has(&[
        "begin:vcalendar",
        "not a valid ics",
        "ics invalide",
        "invalid ics",
        "lecture du flux ics",
    ]) {
        return make(
            "bad_ics",
            "Ce que le lien renvoie n’est pas un calendrier ICS lisible.",
            "Vérifie que le lien se termine bien par un fichier .ics, ou recopie-le depuis le service d’origine.",
            raw,
        );
    }
    if has(&[
        "pas dans les dossiers autorisés",
        "aucun dossier autorisé",
        "local_roots",
        "outside the allowed",
    ]) {
        return make(
            "folder_outside",
            "Ce dossier est en dehors des emplacements autorisés.",
            "Ajoute son dossier parent dans [sources] local_roots de config.toml, puis redémarre Helvyx.",
            raw,
        );
    }
    if has(&[
        "permission denied",
        "accès refusé",
        "operation not permitted",
    ]) {
        return make(
            "folder_denied",
            "Helvyx n’a pas le droit de lire ce dossier.",
            "Donne à l’utilisateur « helvyx » un accès en lecture au dossier.",
            raw,
        );
    }
    if has(&[
        "local folder does not exist",
        "no such file or directory",
        "n’existe pas",
        "n'existe pas",
        "not a directory",
    ]) {
        return make(
            "folder_missing",
            "Le dossier de cette source n’existe plus.",
            "Remets le dossier à sa place (disque monté ?), ou retire la source.",
            raw,
        );
    }
    if has(&[
        "no space left",
        "disk is full",
        "database or disk is full",
        "espace disque",
    ]) {
        return make(
            "disk_full",
            "Le disque du serveur est plein.",
            "Libère de la place sur le serveur (voir État du hub), puis relance la synchro.",
            raw,
        );
    }
    if has(&[
        "verrou de synchronisation",
        "database is locked",
        "sync lock",
        "already running",
    ]) {
        return make(
            "busy",
            "Une autre synchronisation est déjà en cours.",
            "Attends qu’elle se termine, puis relance.",
            raw,
        );
    }
    make(
        "unknown",
        "Erreur inattendue pendant la synchro.",
        "Relance la synchro ; si ça continue, regarde le détail technique.",
        raw,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code(raw: &str) -> &'static str {
        explain(raw).code
    }

    #[test]
    fn every_known_case_maps_to_plain_french() {
        for (raw, want) in [
            ("parsing ics source config", "config"),
            ("parsing local source config", "config"),
            (
                "adresse locale ou privée refusée (autoriser avec [sources] allow_private_ics = true)",
                "private_address",
            ),
            ("adresse du flux ICS invalide", "bad_url"),
            ("adresse invalide : nom de domaine manquant", "bad_url"),
            ("le flux ICS a répondu 401 Unauthorized", "http_auth"),
            ("le flux ICS a répondu 403 Forbidden", "http_auth"),
            ("le flux ICS a répondu 404 Not Found", "http_not_found"),
            ("le flux ICS a répondu 429 Too Many Requests", "http_busy"),
            (
                "le flux ICS a répondu 503 Service Unavailable",
                "http_server",
            ),
            ("le flux ICS a répondu 418 I'm a teapot", "http_other"),
            ("flux ICS trop volumineux (max 20 Mo)", "too_big"),
            ("flux ICS injoignable : délai dépassé", "timeout"),
            ("flux ICS injoignable : connexion impossible", "unreachable"),
            ("flux ICS injoignable : erreur réseau", "unreachable"),
            ("flux ICS injoignable : redirection refusée", "redirect"),
            (
                "lecture du flux ICS : error decoding response body",
                "bad_ics",
            ),
            (
                "local folder does not exist: /srv/vault/cours",
                "folder_missing",
            ),
            ("Permission denied (os error 13)", "folder_denied"),
            (
                "ce dossier n'est pas dans les dossiers autorisés",
                "folder_outside",
            ),
            ("verrou de synchronisation indisponible", "busy"),
            (
                "error returned from database: (code: 13) database or disk is full",
                "disk_full",
            ),
            ("quelque chose d'imprévu", "unknown"),
            ("", "unknown"),
        ] {
            assert_eq!(code(raw), want, "{raw}");
        }
    }

    #[test]
    fn messages_are_french_with_a_next_step_and_unknown_keeps_its_detail() {
        let f = explain("le flux ICS a répondu 404 Not Found");
        assert_eq!(f.message, "Le calendrier est introuvable (HTTP 404).");
        assert!(f.action.contains("lien ICS"));
        assert_eq!(f.detail, "le flux ICS a répondu 404 Not Found");
        let u = explain("boum interne");
        assert_eq!(u.message, "Erreur inattendue pendant la synchro.");
        assert_eq!(u.detail, "boum interne");
    }

    #[test]
    fn no_token_survives_in_the_detail() {
        let f = explain(
            "error sending request for url (https://u:pw@moodle.ex.ch/cal/TOK/export.php?authtoken=SECRET123&x=1#FR): timeout",
        );
        for leaked in ["SECRET123", "TOK", "pw", "FR)"] {
            assert!(!f.detail.contains(leaked), "{}", f.detail);
        }
        assert!(f.detail.contains("moodle.ex.ch/…"), "{}", f.detail);
        assert_eq!(f.code, "timeout");
        let g = explain("flux https://a.ch/x.ics?token=ABC injoignable : connexion impossible");
        assert!(!g.detail.contains("ABC"), "{}", g.detail);
        assert_eq!(explain("a ? b").detail, "a ? b");
    }

    #[test]
    fn keywords_inside_hosts_or_unrelated_texts_do_not_match() {
        // A host hint that merely contains « dns » or « timeout ».
        assert_eq!(
            code("flux https://dns.google/cal/T.ics illisible"),
            "unknown"
        );
        assert_eq!(code("flux https://my-dns.ch/x illisible"), "unknown");
        assert_eq!(
            code("flux https://timeout.example.ch/x illisible"),
            "unknown"
        );
        // « outside » in an OS error is not the allowed-roots case.
        assert_eq!(code("write failed: outside of the file range"), "unknown");
        assert_eq!(code("a redirected page was fine"), "unknown");
        // The real cases still match.
        assert_eq!(code("dns error: failed"), "unreachable");
        assert_eq!(code("lookup: DNS failure"), "unreachable");
        assert_eq!(code("path is outside the allowed roots"), "folder_outside");
        assert_eq!(code("request timeout"), "timeout");
    }
}

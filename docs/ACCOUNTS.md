# Comptes et connexions

Tout ce à quoi il faut se connecter, dans l'ordre, avec ce qui est déjà fait et
ce qui reste à faire. **Aucun mot de passe ne doit être envoyé dans le chat, un
commit ou un fichier non protégé.**

## Vue d'ensemble

| # | Compte | Où | Pour quoi | État |
|---|---|---|---|---|
| 1 | **Helix** (local) | `helix user add` | ouvrir l'interface | à faire (1 commande) |
| 2 | **GitHub** `helyx7` | `gh auth login` | dépôt privé, CI | ✓ fait |
| 3 | **Moodle EPSIC** | navigateur | cours, échéances via ICS | à faire |
| 4 | **Microsoft 365** (×2) | navigateur + Entra | Outlook, Teams, SharePoint | à faire |
| 5 | **Tailscale** | tailscale.com | HTTPS mobile, accès distant | à faire |
| 6 | **ntfy** | ntfy.sh | notifications Android | aucun compte, juste un sujet |
| 7 | **Obsidian** | dossier local | notes et tâches | aucun compte |
| 8 | **Routeur Swisscom** | 192.168.1.1 | redirection WireGuard | à faire (toi seul) |
| 9 | **VPS** | — | relais de secours | **inutile** |

## 1. Helix — le compte local

```bash
~/.local/bin/helix user add aidan
```

Le mot de passe est demandé **deux fois, sans l'afficher**. Huit caractères
minimum. C'est le seul mot de passe que Helix stocke (argon2id).

Ensuite : <http://127.0.0.1:8788> (ou le port de ton `config.toml`).

## 2. GitHub — déjà connecté

Compte `helyx7`, dépôt privé <https://github.com/helyx7/helix>, scope
`workflow` ajouté. Rien à refaire. Pour vérifier :

```bash
gh auth status
```

## 3. Moodle EPSIC — export du calendrier

1. Connecte-toi à <https://moodle.epsic.ch> dans ton navigateur.
2. **Calendrier** → **Exporter** (ou « Exporter le calendrier »).
3. Choisis **tous les événements**, puis **Obtenir l'URL du calendrier**.
4. Copie l'URL (`https://moodle.epsic.ch/calendar/export_execute.php?...`).

Puis :

```bash
~/.local/bin/helix source add-ics "Moodle EPSIC 1251" "<URL>" --category École
~/.local/bin/helix sync
```

L'URL contient un token personnel : elle vaut un mot de passe. Ne la colle pas
dans le chat ; ajoute-la directement en local. Si Moodle régénère le token, il
suffit de recréer la source.

Ce que ça donne : cours, devoirs datés, événements. Pas les fichiers PDF du
cours (ils viendront par SharePoint ou un dossier local).

## 4. Microsoft 365 — deux comptes

Il faut **deux adresses** (école et personnelle/travail). Ne les envoie pas
avec un mot de passe : l'authentification se fait par **device code**, dans ton
navigateur.

Étapes, une fois les adresses connues :

Procédure détaillée avec les deux options (ICS immédiat ou Graph) :
[`OUTLOOK.md`](OUTLOOK.md).

1. Enregistrer une application dans Entra (Azure AD) → **App registrations**.
   - Si l'école affiche « pas la permission », c'est bloqué : on reste sur ICS
     + liens SharePoint, déjà supportés.
2. Autoriser les permissions minimales : `Mail.Read`, `Calendars.Read`,
   `Files.Read.All`, `Chat.Read`.
3. Lancer `helix auth microsoft` (à venir) : Helix affiche un code, tu ouvres
   `https://microsoft.com/devicelogin`, tu colles le code, tu approuves.
4. Les tokens vont dans la table `secrets` (chiffrés), jamais dans un fichier
   de config.

**À fournir :** les deux adresses e-mail uniquement. Puis je lance le flux et
tu approuves dans le navigateur. Je ne verrai jamais le mot de passe.

## 5. Tailscale — HTTPS et accès distant

1. Crée un compte sur <https://tailscale.com> (Google, GitHub ou e-mail).
2. Sur l'ordinateur/Pi :

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
sudo tailscale serve --bg 8787
```

3. Sur le téléphone : app **Tailscale**, même compte, **Connected**.
4. Recopie l'URL `https://….ts.net` dans `config.toml` (voir
   `docs/ANDROID.md`).

Gratuit pour un usage personnel (jusqu'à 3 utilisateurs / 100 appareils).

## 6. ntfy — aucun compte

Avec `ntfy.sh`, il suffit d'un **sujet** long et aléatoire :

```bash
openssl rand -hex 12
```

`config.toml` :

```toml
[notifications]
ntfy_url = "https://ntfy.sh"
ntfy_topic = "helix-<les 24 caractères>"
```

Sur le téléphone : app ntfy → *Subscribe to topic* → même sujet. C'est tout.

Le serveur public voit le contenu des messages. Pour du privé, héberge ntfy sur
le Pi plus tard (même principe, `ntfy_url` change).

## 7. Obsidian — aucun compte

Un vault est un simple dossier. Il suffit de son chemin :

```bash
~/.local/bin/helix source add-local "Obsidian" "$HOME/chemin/du/vault" --category Notes
```

Aujourd'hui l'ingestion traite chaque fichier comme un document. Le kind
`obsidian` dédié (frontmatter, wikilinks, `- [ ]` tâches) est prévu.

## 8. Routeur Swisscom — redirection WireGuard

À faire **par toi**, dans l'interface du routeur (mot de passe jamais partagé) :

- UDP **51820** → IP locale du Pi ;
- réserver l'IP du Pi en DHCP ;
- noter l'IPv4 publique (déjà connue : `188.62.246.196`).

Si le routeur refuse, Tailscale suffit et le VPS reste inutile.

## 9. VPS — non

Un VPS (~6 CHF/mois) ne sert que si **ni** la redirection de port **ni**
Tailscale ne fonctionnent. Avec une IPv4 publique Swisscom et Tailscale, ce
n'est pas nécessaire. `helix doctor` le confirme.

## Ordre recommandé

```bash
# 1. le compte et l'interface
helix user add aidan
# 2. une première source qui marche tout de suite
helix source add-local "Obsidian" "$HOME/chemin/du/vault" --category Notes
helix sync
# 3. vérifier
helix doctor
# 4. téléphone
helix connect
```

Moodle et Microsoft ensuite, quand les URL/adresses sont disponibles.

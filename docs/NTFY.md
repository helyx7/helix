# ntfy — notifications Helix sur Android

> **Depuis le 2026-12-01 : ntfy privé sur CT `<CT>`**, plus ntfy.sh. Serveur
> `https://<machine>.<tailnet>.ts.net:8443` (tailnet seulement), sujet `helix`, accès refusé
> sans compte. Helix publie sur `http://127.0.0.1:2586` avec le jeton de
> `/srv/helix/secrets/ntfy.env`. Nouveau lecteur, sur CT `<CT>` :
> `ntfy user add NOM && ntfy access NOM helix read-only`. Dans l'application Android :
> ajouter l'utilisateur pour ce serveur, s'abonner à `helix`, activer la livraison
> instantanée, garder Tailscale actif. La suite décrit l'ancienne installation ntfy.sh.

Helix envoie ses notifications à un **sujet ntfy** ; le téléphone y est abonné
avec l'application ntfy. Le serveur ntfy est `https://ntfy.sh` (public).

## 1. Pourquoi un jeton

Les boutons « Terminer » / « Reporter » envoient des requêtes à Helix depuis
ntfy.sh. Sur un serveur public, un sujet sans protection et sans jeton expose
ces actions. `helix doctor` le signale. Il faut donc :

1. un **sujet long et secret** (déjà en place) ;
2. un **compte ntfy.sh** et un **jeton d'accès** (`tk_…`) pour Helix ;
3. un **accès protégé** : le sujet n'est lisible que par ton compte.

## 2. Créer le compte et le jeton (sur le téléphone ou le navigateur)

1. Ouvre <https://ntfy.sh/account> et crée un compte (e-mail + mot de passe).
   Le mot de passe est uniquement pour toi : **ne le donne à personne, ne le
   mets pas dans le repo**.
2. Dans le compte, section **Access tokens** → **Create token**.
   Donne un libellé : `helix-<CT>`. Copie le jeton (`tk_…`) : il n'est
   affiché qu'une fois.
3. Dans la section des droits du sujet, réserve le sujet à ton compte
   (lecture + écriture) pour `helix-…` (le sujet de `config.toml`).

## 3. Installer le jeton sur le serveur (CT `<CT>`)

Le jeton n'est **jamais** écrit dans `config.toml` ni dans Git. Il est placé
dans un fichier `chmod 640` lu par systemd.

```bash
pct enter <CT>                    # depuis l'hôte `<hôte>`
cd /root/helix && git pull       # récupère scripts/ntfy-token.sh
./scripts/ntfy-token.sh set      # saisie masquée du jeton, puis test
./scripts/ntfy-token.sh status   # « jeton présent » (sans l'afficher)
```

`deploy/helix.service` lit `EnvironmentFile=-/srv/helix/secrets/ntfy.env`.
Redémarre le service après la première installation : `./scripts/install.sh system`.

## 4. Abonner le téléphone (Android)

1. Installe **ntfy** (Play Store ou F-Droid).
2. Paramètres → **Utilisateurs** → ajoute `ntfy.sh` avec ton compte et ton mot
   de passe (ou le jeton, selon la version de l'application).
3. **+** → sujet `helix-…` (le même que `ntfy_topic`) → abonne-toi.
4. Teste depuis le serveur :

```bash
pct exec <CT> -- runuser -u helix -- env HELIX_CONFIG=/srv/helix/config.toml \
  HELIX_DATA_DIR=/srv/helix/data /usr/local/bin/helix notify test
```

Si rien n'arrive : vérifie le sujet, l'abonnement et les droits du sujet.

## 5. Gérer le jeton au quotidien

| Action | Commande (sur CT `<CT>`) |
|---|---|
| voir s'il est installé | `./scripts/ntfy-token.sh status` |
| changer le jeton | `./scripts/ntfy-token.sh set` (ancien jeton remplacé) |
| retirer le jeton localement | `./scripts/ntfy-token.sh revoke` |
| tester | `helix notify test` (commande ci-dessus) |

**Révocation complète** : sur ntfy.sh → compte → **Access tokens** → supprimer
`helix-<CT>`, puis `./scripts/ntfy-token.sh revoke` sur le serveur.

**Perte ou fuite du jeton** : révoque-le sur ntfy.sh, crée-en un nouveau, puis
`set`. L'ancien jeton ne fonctionne plus une fois révoqué.

Règles :
- le jeton ne va ni dans le chat, ni dans Git, ni dans `config.toml` ;
- le sujet reste secret ;
- le mot de passe du compte ntfy.sh est gardé dans ton gestionnaire de mots de passe.

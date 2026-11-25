# Connecter un téléphone (Android / iPhone)

Objectif : Helix installé comme une application, avec les notifications et le
calendrier, en cinq minutes et une seule fois.

Deux prérequis, tous les deux vérifiés par `helix doctor` :

1. une URL **https** (une PWA ne s'installe pas depuis `http://`) ;
2. un **sujet ntfy** (sinon le téléphone ne reçoit rien).

## 1. Obtenir HTTPS

### Option A — Tailscale (recommandé, gratuit, 2 minutes)

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
sudo tailscale serve --bg 8787
```

Tailscale affiche une URL du type `https://helix.<ton-tailnet>.ts.net`.
Déclare-la comme adresse publique et redémarre :

```toml
# ~/.config/helix/config.toml
[server]
base_url = "https://helix.<ton-tailnet>.ts.net"
secure_cookies = true
```

```bash
systemctl --user restart helix      # ou: sudo systemctl restart helix
```

C'est cette URL qu'il faut utiliser **partout** (téléphone, PC, PWA). Elle ne
change pas.

### Option B — ton domaine + Caddy

Voir `deploy/Caddyfile` et `docs/REMOTE-ACCESS.md`. Il faut un domaine
(~10.–/an) et les ports 80/443 ouverts.

### Pourquoi pas WireGuard seul ?

WireGuard chiffre le transport, mais l'URL reste `http://10.8.0.1:8787` : pas de
certificat, donc pas d'installation PWA. WireGuard reste excellent pour le PC
et les transferts ; l'URL canonique du téléphone doit être en HTTPS
(Tailscale ou domaine).

## 2. Configurer ntfy

Choisis un sujet long, aléatoire, impossible à deviner (par exemple
`helix-a7f3c9e1b2d4`). Dans `config.toml` :

```toml
[notifications]
desktop = true
ntfy_url = "https://ntfy.sh"
ntfy_topic = "helix-a7f3c9e1b2d4"
# ntfy_token = "..."   # seulement si tu auto-héberges ntfy avec auth
quiet_start = "22:30"
quiet_end = "07:00"
```

Redémarre le service. Puis, sur le téléphone :

1. installe **ntfy** (F-Droid ou Play Store) ;
2. **Subscribe to topic** → colle exactement le même sujet ;
3. dans les réglages Android, autorise les notifications et **désactive
   l'optimisation de batterie** pour ntfy (sinon les messages arrivent en
   retard) ;
4. teste : dans Helix, **Réglages → Notifications → Envoyer un test**, ou
   `curl -d "test" https://ntfy.sh/<sujet>`.

Le serveur public ntfy voit le contenu des messages. Pour du privé, héberge
ntfy sur le Pi et mets `ntfy_url` en conséquence.

## 3. Installer la PWA

1. `helix connect` affiche l'URL, le sujet ntfy et un **QR code**.
2. Scanne le QR code, ou ouvre l'URL dans le navigateur du téléphone.
3. Connecte-toi avec le compte Helix.
4. **Android/Chrome** : menu ⋮ → « Installer l'application ».
   **iOS/Safari** : Partager → « Sur l'écran d'accueil ».
5. L'icône Helix apparaît comme une application.

Notes iOS : les notifications web ne fonctionnent que sur iOS 16.4+ et
seulement si la PWA est installée. L'app ntfy, elle, fonctionne partout — c'est
pour ça qu'on l'utilise.

## 4. Calendrier

Dans Google Calendar / Etar / l'app Calendrier du téléphone :

- **Ajouter un calendrier → Depuis une URL** ;
- colle l'adresse affichée par `helix connect`
  (`https://…/cal/<token>/helix.ics`).

Le token est un secret de lecture : ne le partage pas. Pour le révoquer, change
`calendar.token` dans `config.toml` et redémarre.

## 5. Vérifier

```bash
helix doctor
```

La ligne **Téléphone Android** doit être verte :

```
✓ Téléphone Android   prêt : ouvrir https://… dans Chrome puis « Installer l'application »
```

## Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| Pas de bouton « Installer » | URL en http, ou déjà installée | `helix doctor`, vérifier la ligne HTTPS |
| Notifications muettes | mauvais sujet, batterie optimisée | revérifier le sujet, désactiver l'optimisation pour ntfy |
| « Connexion impossible » hors de la maison | Tailscale arrêté sur le téléphone | ouvrir l'app Tailscale et se connecter |
| Session perdue sans cesse | cookie `Secure` sans HTTPS | `secure_cookies = false` en http, ou passer en https |
| Le calendrier ne se met pas à jour | abonnement en cache | forcer la synchro de l'app calendrier |
| QR code illisible | terminal trop petit | agrandir la fenêtre, ou copier l'URL |

## Si tu utilises WireGuard pour le PC

Garde l'URL Tailscale comme origine de la PWA. Sur le PC, WireGuard peut
coexister : il donne accès au Pi et au LAN, sans changer l'URL du téléphone.

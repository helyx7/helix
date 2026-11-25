# Connecter un téléphone (Android / iPhone)

Trois choses, une seule fois :

1. **sur l'ordinateur** : obtenir une URL `https` et un sujet ntfy ;
2. **sur le téléphone** : installer trois applications (Tailscale, ntfy, Chrome) ;
3. **vérifier** : `helix doctor` doit afficher la ligne « Téléphone Android » en vert.

Le téléphone ne se connecte **jamais** directement au port 8787/8788 : il passe par
Tailscale (ou par un domaine HTTPS). C'est ce qui donne un certificat valide et
permet d'installer la PWA.

Helix s'installe comme une **PWA plein écran** depuis Chrome : c'est
l'application Android pour le moment, pas un APK distinct. L'en-tête et la
navigation restent fixes; seuls les contenus longs (listes et documents)
défilent dans la zone de travail.

> Port : les exemples utilisent `8787`. Si ton `config.toml` dit autre chose
> (`grep '^port' ~/.config/helix/config.toml`), remplace partout.

---

## Partie 1 — sur l'ordinateur (ou le Raspberry Pi)

### 1.1 Obtenir HTTPS avec Tailscale (recommandé, gratuit, 5 minutes)

```bash
curl -fsSL https://tailscale.com/install.sh | sh
sudo tailscale up
sudo tailscale serve --bg 8787
```

La dernière commande affiche une URL du type :

```
https://helix.ton-tailnet.ts.net
```

Déclare-la comme adresse officielle dans `~/.config/helix/config.toml` :

```toml
[server]
base_url = "https://helix.ton-tailnet.ts.net"
secure_cookies = true
```

Puis redémarre :

```bash
systemctl --user restart helix        # poste de bureau
sudo systemctl restart helix          # Raspberry Pi (service système)
```

Vérifie depuis l'ordinateur :

```bash
curl -fsS https://helix.ton-tailnet.ts.net/healthz
# {"ok":true,"service":"helix"}
```

**Pourquoi Tailscale et pas WireGuard seul ?** WireGuard chiffre le transport,
mais l'adresse reste `http://10.0.0.x:8787` : pas de certificat, donc pas
d'installation PWA. WireGuard reste utile pour le PC et les transferts ;
Tailscale fournit l'URL HTTPS dont le téléphone a besoin.

**Alternative sans Tailscale** : un domaine (~10.–/an) + Caddy + ports 80/443.
Voir `docs/REMOTE-ACCESS.md`. Le résultat doit être le même : une URL `https`.

### 1.2 Choisir un sujet ntfy

Aucun compte n'est nécessaire avec `ntfy.sh`. Il faut juste un **sujet secret**,
long et impossible à deviner :

```bash
openssl rand -hex 12
# exemple : 9f3c1a7b2e4d6f8a0b1c2d3e
```

Dans `~/.config/helix/config.toml` :

```toml
[notifications]
desktop = true
ntfy_url = "https://ntfy.sh"
ntfy_topic = "helix-9f3c1a7b2e4d6f8a0b1c2d3e"
quiet_start = "22:30"
quiet_end = "07:00"
```

Redémarre le service, puis teste :

```bash
curl -d "test helix" https://ntfy.sh/helix-9f3c1a7b2e4d6f8a0b1c2d3e
```

Si le téléphone n'est pas encore abonné, le message est simplement perdu : ce
n'est pas grave, on retestera à la partie 3.

### 1.3 Afficher l'URL et le QR code

```bash
helix connect
```

La commande dit exactement ce qui est prêt et ce qui manque, affiche le QR code
(seulement si l'URL est en `https`) et rappelle le sujet ntfy.

---

## Partie 2 — sur le téléphone Android

### 2.1 Installer Tailscale (obligatoire avec l'option 1.1)

1. Play Store → **Tailscale**.
2. Ouvre l'app → **Sign in** avec **le même compte** que sur l'ordinateur
   (Google, GitHub, Microsoft ou e-mail).
3. Active l'interrupteur **Connected**.
4. Ouvre l'URL `https://helix.….ts.net` dans Chrome : la page de connexion
   Helix doit apparaître.

Si l'URL ne répond pas : Tailscale est déconnecté, ou le téléphone n'est pas
sur le même tailnet.

### 2.2 Installer ntfy (notifications)

1. Play Store ou **F-Droid** → **ntfy**.
2. Bouton **+** → **Subscribe to topic** → colle **exactement** le sujet
   (`helix-…`), sans espace.
3. Android → Paramètres → Applications → ntfy → Notifications : **autoriser**.
4. Dans les réglages de notification ntfy, choisis **Alerte** (pas Silencieux)
   et autorise l'affichage sur l'écran verrouillé.
5. Batterie → **Sans restriction** (sinon les notifications peuvent arriver en
   retard, voire jamais).
6. Test : `curl -d "test" https://ntfy.sh/<sujet>` depuis l'ordinateur, puis
   verrouille le téléphone pour vérifier l'écran verrouillé.

Quand une tâche ouverte dépasse son échéance, le serveur envoie une seule
notification ntfy prioritaire. Elle arrive même si Helix est fermé ou que
l'écran du téléphone est verrouillé. En touchant la notification, Helix s'ouvre
sur l'adresse Tailscale : Tailscale doit donc être connecté pour accéder aux
détails et choisir « Terminer », « Garder en retard » ou « Reporter ».

Le serveur doit être allumé et connecté à Internet pour envoyer ce rappel.
S'il était arrêté, il rattrape les échéances récentes à son redémarrage.

### 2.3 Installer Helix comme application (PWA)

1. Ouvre l'URL `https://…` dans **Chrome** (pas dans un navigateur intégré).
2. Connecte-toi avec le compte Helix.
3. Menu **⋮** → **Installer l'application** (ou « Ajouter à l'écran d'accueil »).
4. L'icône Helix apparaît sur l'écran d'accueil ; elle s'ouvre en plein écran,
   comme une application.

Helix est une **PWA installable** avec manifeste, icônes, service worker et
navigation mobile. L'écran et les barres de navigation restent fixes; seules
les listes et les pages longues défilent à l'intérieur, comme dans une app.
Si le serveur est indisponible, Helix affiche un écran « hors ligne » avec les
étapes de reconnexion et un bouton Réessayer. Les données (`/api/…`) ne sont
pas gardées en cache : l'app ne présente pas des notes ou dates périmées.

### 2.4 Ajouter le calendrier

L'app Google Calendar pour Android **n'accepte pas** les abonnements par URL.
Deux solutions :

- **Google Calendar** : ouvre `calendar.google.com` dans Chrome (version
  ordinateur), « Autres agendas » → **+** → **À partir de l'URL**, colle
  l'adresse donnée par `helix connect` (`https://…/cal/<token>/helix.ics`).
  L'agenda apparaît ensuite sur le téléphone après synchronisation.
- **Etar** (F-Droid) ou une app qui gère les abonnements ICS : ajoute l'URL
  directement.

Le token du calendrier est un secret de lecture : ne le partage pas.

### 2.5 Vérifier

- Envoie une notification depuis Helix → **Réglages → Envoyer un test**.
- Verrouille le téléphone et envoie un test ntfy : la notification doit
  apparaître sur l'écran verrouillé.
- Rouvre la PWA et vérifie que les tâches, l'agenda et le bouton de
  synchronisation restent utilisables dans la navigation mobile.
- `helix doctor` sur l'ordinateur doit montrer :

```
✓ Téléphone Android   prêt : ouvrir https://… dans Chrome puis « Installer l'application »
```

---

## Application, PWA ou Termux ?

| Besoin | Solution | Statut |
|---|---|---|
| Utiliser Helix tous les jours | **PWA installée** (icône, plein écran, hors ligne) | prêt |
| Recevoir les rappels, écran verrouillé inclus | **app ntfy** | prêt |
| Joindre le serveur hors de la maison | **app Tailscale** | prêt |
| Terminal, diagnostic, SSH | **Termux** (optionnel) | prêt, non requis |
| APK autonome dans le Play Store | TWA/Bubblewrap | pas encore |

Il n'y a **pas d'APK** pour l'instant : la PWA installée est l'application. Elle
s'installe et s'épingle sans passer par un store. Son shell s'ouvre hors ligne; un
APK (wrapper TWA) pourra être ajouté plus tard sans changer le backend.

### Termux (optionnel)

Termux ne remplace pas la PWA : c'est un terminal Android pour vérifier ou
scripter. Installe-le depuis **F-Droid** (la version Play Store est obsolète).

```bash
pkg update && pkg install curl
curl -fsS https://helix.….ts.net/healthz

# Recevoir les notifications ntfy en direct dans le terminal :
curl -s https://ntfy.sh/helix-9f3c…/json

# Ouvrir Helix depuis le terminal :
termux-open-url https://helix.….ts.net
```

Avec `openssh`, Termux peut aussi se connecter au Pi :

```bash
pkg install openssh
ssh aidan@10.0.0.x        # via WireGuard, ou l'IP Tailscale
```

---

## iPhone (bonus)

Même principe : app **Tailscale**, app **ntfy**, puis Safari → Partager →
**Sur l'écran d'accueil**. Les notifications web iOS exigent iOS 16.4+ et une
PWA installée ; l'app ntfy fonctionne partout, c'est pour ça qu'on l'utilise.

---

## Dépannage

| Symptôme | Cause probable | Solution |
|---|---|---|
| Pas de bouton « Installer » | URL en `http://`, ou déjà installée | `helix doctor` ; passer en `https` |
| L'URL `ts.net` ne répond pas | Tailscale déconnecté sur le téléphone | ouvrir Tailscale → Connected |
| Notifications muettes | mauvais sujet, batterie optimisée | recopier le sujet ; « Sans restriction » |
| Session perdue sans cesse | cookie `Secure` sans HTTPS | `secure_cookies = false` en http, ou passer en https |
| Calendrier absent | Google Calendar mobile n'ajoute pas d'URL | passer par `calendar.google.com` |
| QR code illisible | terminal trop petit | agrandir la fenêtre ou copier l'URL |
| `tailscale serve` échoue | HTTPS pas activé sur le tailnet | `sudo tailscale serve --bg 8787` puis suivre le lien d'activation |

## Ce qu'il ne faut jamais faire

- Exposer le port 8787/8788 directement sur Internet.
- Utiliser un sujet ntfy court ou devinable.
- Partager le token du calendrier.
- Mettre un mot de passe dans un message, un fichier versionné ou un log.

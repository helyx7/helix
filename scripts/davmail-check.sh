#!/usr/bin/env bash
# Vérifie la passerelle DavMail (#34) : IMAP 1143 et CalDAV 1080, en local.
#
#   davmail-check.sh <adresse école>
#
# Le mot de passe n'est jamais un argument : curl le demande lui-même.
set -euo pipefail

LOG="/srv/helvyx/davmail/davmail.log"

if [[ $# -ne 1 || "$1" != *@* ]]; then
  echo "Usage : davmail-check.sh <adresse école>" >&2
  exit 2
fi
addr="$1"
fail=0

echo "1/3 Port IMAP 1143 en écoute sur 127.0.0.1 ?"
if ss -ltn | awk '$4 ~ /127\.0\.0\.1\]?:1143$/ { found = 1 } END { exit !found }'; then
  echo "    OK"
else
  echo "    NON : DavMail ne tourne pas ou n'écoute pas. Voir : systemctl status davmail"
  fail=1
fi

echo "2/3 Connexion IMAP (curl demande le mot de passe) :"
if curl -sS --max-time 300 --user "$addr" imap://127.0.0.1:1143/; then
  echo "    OK : liste des dossiers ci-dessus"
else
  echo "    NON : connexion IMAP refusée (mot de passe DavMail ou jeton)."
  fail=1
fi

echo "3/3 CalDAV sur http://127.0.0.1:1080/users/<adresse>/ :"
code="$(curl -s --max-time 30 -o /dev/null -w '%{http_code}' "http://127.0.0.1:1080/users/$addr/" || true)"
if [[ -n "$code" && "$code" != "000" ]]; then
  echo "    port 1080 répond (HTTP $code)"
else
  echo "    NON : pas de réponse sur le port 1080."
  fail=1
fi

if (( fail )); then
  echo
  echo "Échec. Dernière erreur Microsoft dans le journal :"
  last=""
  if [[ -r "$LOG" ]]; then
    last="$(grep 'AADSTS' "$LOG" | tail -n 1 || true)"
  fi
  if [[ -n "$last" ]]; then
    echo "$last"
    echo
    echo "Refusé par Microsoft : le compte de l'école bloque probablement cet accès."
    echo "Arrête-toi ici et demande l'autorisation à l'école. Ne contourne pas le blocage."
  else
    echo "    (aucune ligne AADSTS trouvée dans $LOG)"
  fi
  exit 1
fi

echo
echo "Tout est OK. Prochaine étape : voir docs/guides/DAVMAIL.md, section « Et ensuite »."

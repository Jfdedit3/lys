#!/bin/bash
# Signs the app: ./sign.sh <private key, in DER> <unsigned.apk> <signed.apk>
# Android only updates an app with one that has the same certificate. It is made again here from the key, always with the
# same bytes, so that the key is the only thing to keep.
set -euo pipefail
key=$1 from=$2 to=$3
tools=$(ls -d "$ANDROID_HOME"/build-tools/3[5-9]* | sort -V | tail -1)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
openssl pkey -inform der -in "$key" -out "$work/key.pem"
cat > "$work/ca.cnf" <<END
[ca]
default_ca = lys
[lys]
database = $work/index
serial = $work/serial
new_certs_dir = $work
default_md = sha256
policy = any
unique_subject = no
[any]
commonName = supplied
[req]
distinguished_name = name
[name]
END
touch "$work/index"
echo 01 > "$work/serial"
openssl req -new -config "$work/ca.cnf" -key "$work/key.pem" -subj /CN=Lys -out "$work/asked.pem"
openssl ca -batch -selfsign -notext -config "$work/ca.cnf" -keyfile "$work/key.pem" -in "$work/asked.pem" \
  -startdate 20260101000000Z -enddate 20760101000000Z -out "$work/cert.pem" 2> /dev/null
openssl pkcs8 -topk8 -nocrypt -outform der -in "$work/key.pem" -out "$work/key.pk8"
"$tools/zipalign" -f -P 16 4 "$from" "$work/aligned.apk"
"$tools/apksigner" sign --key "$work/key.pk8" --cert "$work/cert.pem" --out "$to" "$work/aligned.apk"
rm -f "$to.idsig"
"$tools/apksigner" verify --print-certs "$to"

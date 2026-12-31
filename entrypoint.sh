#!/bin/sh

gpg --quick-gen-key --batch --passphrase 'ruspk' ruspk@synocommunity.com && \
gpg --export --output pgpkey.pem ruspk@synocommunity.com

mkdir packages

# "migrate" as the container's command upgrades the database
exec /usr/local/bin/ruspk "$@"

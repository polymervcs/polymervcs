# syntax=docker/dockerfile:1

# Signs every .rpm in the build context with the GPG key in the gpg_private_key secret, which can't have a passphrase.
# Build with `--secret id=gpg_private_key,env=GPG_PRIVATE_KEY --output type=local,dest=<dir> <folder of .rpm files>`.
FROM debian:stable-slim AS signer
# The secret isn't part of the layer cache's key, so a new REFRESH value is also what makes a new key get used.
ARG REFRESH
RUN apt-get update && apt-get install -y --no-install-recommends gnupg rpm

WORKDIR /rpm
COPY *.rpm ./
# The keyring is a tmpfs mount, so the key isn't left in a layer. The signatures are then checked against the key alone.
RUN --mount=type=secret,id=gpg_private_key,required=true \
    --mount=type=tmpfs,target=/keys \
    set -eu; \
    export GNUPGHOME=/keys/gnupg; \
    mkdir -m 700 "$GNUPGHOME"; \
    gpg --batch --quiet --import /run/secrets/gpg_private_key; \
    key=$(gpg --batch --list-secret-keys --with-colons | awk -F: '$1 == "fpr" { print $10; exit }'); \
    rpmsign --define "_gpg_name $key" --addsign ./*.rpm; \
    gpg --batch --armor --export "$key" > /keys/public.asc; \
    rpmkeys --dbpath /keys/rpmdb --import /keys/public.asc; \
    rpmkeys --dbpath /keys/rpmdb --define '_pkgverify_level all' --checksig --verbose ./*.rpm

FROM scratch
COPY --from=signer /rpm/ /

#!/bin/sh
# Starts HEINJI?! on Azure App Service. Zip uploads lose the executable bit, so run from a copy.
here=$(cd "$(dirname "$0")" && pwd)
cp "$here/heinji" /tmp/heinji && chmod +x /tmp/heinji
export LD_LIBRARY_PATH="$here" SSL_CERT_FILE="$here/ca-certificates.crt" HOST=0.0.0.0
exec /tmp/heinji

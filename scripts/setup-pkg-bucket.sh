#!/bin/sh
# Check the R2 bucket behind pkg.topnetio.com, then save its credentials as
# this repository's GitHub secrets. Run it once, in a terminal.
# Usage: scripts/setup-pkg-bucket.sh [BUCKET]   (default: topnet-pkg)
#
# It asks for the S3 endpoint and the API token's keys, uploads a small file
# the way linux-packages.yml does, reads it back from pkg.topnetio.com and
# deletes it. Nothing is saved unless all of that works.
# Needs: docker, curl, and gh signed in.
set -eu

bucket="${1:-topnet-pkg}"
domain=pkg.topnetio.com
image=amazon/aws-cli:latest
key="setup-check-$(date +%s)-$$.txt"
uploaded=

# Runs `aws` in a container. The keys go in through the environment, so they
# never show up in a process list.
aws_sh() {
  docker run --rm --entrypoint sh \
    -e AWS_ACCESS_KEY_ID -e AWS_SECRET_ACCESS_KEY -e AWS_DEFAULT_REGION=auto \
    -e AWS_REQUEST_CHECKSUM_CALCULATION=when_required \
    -e AWS_RESPONSE_CHECKSUM_VALIDATION=when_required \
    -e R2_ENDPOINT -e BUCKET="s3://$bucket" -e KEY="$key" \
    "$image" -euc "$1"
}

cleanup() {
  if [ -t 0 ]; then stty echo; fi
  if [ -n "$uploaded" ]; then
    # shellcheck disable=SC2016 # expanded in the container
    aws_sh 'aws s3 rm "$BUCKET/$KEY" --endpoint-url "$R2_ENDPOINT" --only-show-errors' ||
      echo "could not delete $key from $bucket; delete it in the dashboard" >&2
  fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

docker info >/dev/null 2>&1 || { echo "Docker isn't running; start it first" >&2; exit 1; }
gh auth status >/dev/null 2>&1 || { echo "gh isn't signed in; run: gh auth login" >&2; exit 1; }

printf 'S3 endpoint (https://<account id>.r2.cloudflarestorage.com): '
read -r endpoint
printf 'Access Key ID: '
read -r AWS_ACCESS_KEY_ID
printf 'Secret Access Key (hidden): '
if [ -t 0 ]; then stty -echo; fi
read -r AWS_SECRET_ACCESS_KEY
if [ -t 0 ]; then stty echo; fi
echo

# The bucket's own page shows the endpoint with the bucket name on the end.
endpoint="${endpoint#https://}"
R2_ENDPOINT="https://${endpoint%%/*}"
case "$R2_ENDPOINT" in
  https://*.r2.cloudflarestorage.com) ;;
  *) echo "that isn't an R2 endpoint: $R2_ENDPOINT" >&2; exit 1 ;;
esac
export R2_ENDPOINT AWS_ACCESS_KEY_ID AWS_SECRET_ACCESS_KEY

echo "Uploading a test file to $bucket..."
uploaded=yes
# shellcheck disable=SC2016 # expanded in the container
aws_sh 'mkdir /tmp/check && printf %s "$KEY" >"/tmp/check/$KEY" &&
  aws s3 sync /tmp/check "$BUCKET" --endpoint-url "$R2_ENDPOINT" --only-show-errors --cache-control no-cache' ||
  { uploaded=; echo "upload failed: check the endpoint, the keys, and that the token can write to $bucket" >&2; exit 1; }

echo "Reading it back from $domain..."
if [ "$(curl -fsS --retry 5 --retry-all-errors --max-time 20 "https://$domain/$key")" != "$key" ]; then
  echo "the upload worked, but https://$domain doesn't serve it: check that the custom domain is Active on $bucket" >&2
  exit 1
fi

echo "Saving the GitHub secrets..."
printf %s "$R2_ENDPOINT" | gh secret set R2_ENDPOINT
printf %s "$AWS_ACCESS_KEY_ID" | gh secret set R2_ACCESS_KEY_ID
printf %s "$AWS_SECRET_ACCESS_KEY" | gh secret set R2_SECRET_ACCESS_KEY
gh variable set R2_BUCKET --body "$bucket"
echo "ok: $bucket is writable, public at $domain, and saved for the release workflow"

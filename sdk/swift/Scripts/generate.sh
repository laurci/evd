#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "$0")/../../.." && pwd)"
out="$root/sdk/swift/Sources/Evd/Generated"

mkdir -p "$out"
protoc \
  --proto_path="$root/proto" \
  --swift_out="$out" \
  --swift_opt=Visibility=Public,FileNaming=DropPath \
  --grpc-swift-2_out="$out" \
  --grpc-swift-2_opt=Visibility=Public,Client=true,Server=false,FileNaming=DropPath \
  "$root/proto/evd/v1/evd.proto"

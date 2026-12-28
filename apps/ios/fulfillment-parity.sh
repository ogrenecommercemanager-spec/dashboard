#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
target="$(uname -m)-apple-ios17.0-simulator"
sdk=$(xcrun --sdk iphonesimulator --show-sdk-path)
sources=(../../packages/contracts/Catalog.swift Merchant.swift)
xcrun --sdk iphonesimulator swiftc -target "$target" -sdk "$sdk" -typecheck "${sources[@]}"
xcrun --sdk iphonesimulator swiftc -target "$target" -sdk "$sdk" -D FULFILLMENT_TEST \
  "${sources[@]}" FulfillmentParity.swift -o "${1:?output path required}"

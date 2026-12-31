#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
device=${1:?Pass an iPhone simulator UDID}
id=local.oem.catalog
flags=()
if [[ ${2:-} == review ]]; then
  id+=.review
  flags=(-D REVIEW_TEST ReviewTest.swift)
elif [[ ${2:-} == staff ]]; then
  id+=.staff
  flags=(-D STAFF_TEST StaffTest.swift)
elif [[ ${2:-} == onboarding ]]; then
  id+=.onboarding
  flags=(-D ONBOARDING_TEST OnboardingParity.swift)
elif [[ ${2:-} == read ]]; then
  id+=.read
  flags=(-D READ_TEST ReadTest.swift)
elif [[ ${2:-} == parity ]]; then
  id+=.parity
  flags=(-D PARITY Parity.swift)
fi
build=$(mktemp -d)
trap 'rm -rf "$build"' EXIT
app="$build/Catalog.app"
mkdir "$app"
cat > "$app/Info.plist" <<PLIST
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>$id</string>
<key>CFBundleName</key><string>OEM Catalog</string>
<key>CFBundleExecutable</key><string>Catalog</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleVersion</key><string>1</string>
<key>CFBundleShortVersionString</key><string>0.1</string>
<key>UILaunchScreen</key><dict/>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
PLIST
xcrun --sdk iphonesimulator swiftc -target "$(uname -m)-apple-ios17.0-simulator" \
  -sdk "$(xcrun --sdk iphonesimulator --show-sdk-path)" \
  ../../packages/contracts/Catalog.swift Merchant.swift ${flags[@]+"${flags[@]}"} -o "$app/Catalog"
codesign -s - "$app"
xcrun simctl bootstatus "$device" -b
xcrun simctl install "$device" "$app"
if [[ $id == *.review ]]; then
  echo "Installed isolated review test bundle"
elif [[ $id == *.staff ]]; then
  echo "Installed isolated staff test bundle"
elif [[ $id == *.read ]]; then
  echo "Installed isolated catalog read test bundle"
elif [[ $id == *.onboarding ]]; then
  echo "Installed isolated onboarding test bundle"
elif [[ $id == *.parity ]]; then
  python3 parity.py "$device" "$id"
else
  xcrun simctl launch --terminate-running-process "$device" "$id"
fi

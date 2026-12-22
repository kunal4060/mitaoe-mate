// swift-tools-version:5.9
import PackageDescription

// The Rust core for the Kotlin Toolchain's `localSwiftPackage` (clang module `MmateFfi`).
// scripts/build-rust-ios.sh builds MmateFfi.xcframework (gitignored).
let package = Package(
    name: "MmateFfi",
    platforms: [.iOS(.v14)],
    products: [.library(name: "MmateFfi", targets: ["MmateFfi"])],
    targets: [.binaryTarget(name: "MmateFfi", path: "MmateFfi.xcframework")]
)

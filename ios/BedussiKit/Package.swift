// swift-tools-version: 6.2
import PackageDescription

let package = Package(
    name: "BedussiKit",
    platforms: [.iOS(.v26), .macOS(.v15)],
    products: [.library(name: "BedussiKit", targets: ["BedussiKit"])],
    targets: [
        .target(name: "BedussiKit"),
        .testTarget(name: "BedussiKitTests", dependencies: ["BedussiKit"]),
    ],
    swiftLanguageModes: [.v6]
)

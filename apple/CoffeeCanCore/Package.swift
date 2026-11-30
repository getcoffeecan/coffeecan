// swift-tools-version: 5.9
import PackageDescription

// Run scripts/build-apple.sh first: it produces CoffeeCanFFI.xcframework and
// the generated bindings this package compiles.
let package = Package(
    name: "CoffeeCanCore",
    platforms: [.macOS(.v14), .iOS(.v17)],
    products: [
        .library(name: "CoffeeCanCore", targets: ["CoffeeCanCore"]),
        // Linked by the iPhone app's Xcode project (apple/project.yml).
        .library(name: "CoffeeCanDev", targets: ["CoffeeCanDev"]),
        .executable(name: "coffeecan-probe", targets: ["CoffeeCanProbe"]),
        .executable(name: "CoffeeCanApp", targets: ["CoffeeCanApp"]),
        .executable(name: "CoffeeCan", targets: ["CoffeeCan"]),
    ],
    targets: [
        // The Rust core as a static library, with its C header.
        .binaryTarget(name: "coffeecanFFI", path: "CoffeeCanFFI.xcframework"),
        // The generated Swift bindings. This is what apps import.
        .target(name: "CoffeeCanCore", dependencies: ["coffeecanFFI"]),
        // Development only: tokens from the file the Rust CLI writes.
        .target(name: "CoffeeCanDev", dependencies: ["CoffeeCanCore"]),
        // Headless check that Swift can drive the core end to end.
        .executableTarget(name: "CoffeeCanProbe", dependencies: ["CoffeeCanCore", "CoffeeCanDev"]),
        // A bare window showing a synced portfolio. Not the real app.
        .executableTarget(name: "CoffeeCanApp", dependencies: ["CoffeeCanCore", "CoffeeCanDev"]),
        // The Mac app: Google sign-in, keychain, and the interface.
        .executableTarget(name: "CoffeeCan", dependencies: ["CoffeeCanCore", "CoffeeCanDev"]),
    ],
    swiftLanguageVersions: [.v5]
)

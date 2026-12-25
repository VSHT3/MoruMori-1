# MoruMori on iPhone and iPad (and Watch, TV, Vision Pro)

A board to play on against the engine, which runs inside the app. No internet,
no accounts, no data leaves the phone.

```
brew install xcodegen
rustup target add aarch64-apple-ios-sim aarch64-apple-ios     # simulator, iPhone
apple/build.sh            # or: apple/build.sh watch | tv | vision
```

It needs Xcode and [Rust](https://rustup.rs). It installs nothing by itself: if
Rust lacks a library, for another device or on an Intel Mac, the build stops and
says which.

This builds the app for the simulator and writes `apple/MoruMori.xcodeproj`,
which Xcode opens as usual. To change the project, edit `project.yml`.

On a real iPhone:

1. Run `apple/build.sh`, open `apple/MoruMori.xcodeproj` in Xcode and connect the phone (Developer Mode on, in its settings under Privacy & Security).
2. Target MoruMori, Signing & Capabilities: choose your team (a free Apple ID is enough) and change the bundle identifier to one of your own.
3. Choose the phone and press Run. With a free Apple ID the app works for seven days, then press Run again.

| | |
|---|---|
| `Door/` | the three C functions between app and engine (`src/library.rs`) |
| `App/` | the app; the rules of chess come from the engine |
| `engine.sh` | builds the engine; Xcode calls it by itself |
| `Tests/` | the engine in the simulator, and a finger that plays |

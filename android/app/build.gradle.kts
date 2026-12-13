plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}
val nori = providers.gradleProperty("nori").orNull == "true"
val noriHost = rootProject.file("../packaging/android-nori")
val appVersion = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.toml")).asText.map { manifest ->
    val workspacePackage = manifest.substringAfter("[workspace.package]", "").substringBefore("\n[")
    Regex("""(?m)^version\s*=\s*"([^"]+)"""").find(workspacePackage)?.groupValues?.get(1)
        ?: error("Workspace package version is missing from Cargo.toml")
}
val bundledAssetsDirectory = layout.buildDirectory.dir("generated/bundledAssets")
val bundledAssets = tasks.register<Sync>("bundledAssets") {
    from(rootProject.file("../assets/loading-shrimp.gif"))
    mapOf(
        "vendor/pocketsphinx/LICENSE" to "PocketSphinx-code.txt",
        "vendor/pocketsphinx/MODEL-LICENSE" to "PocketSphinx-model.txt",
        "vendor/rhubarb-lip-sync/LICENSE" to "Rhubarb-Lip-Sync.txt",
        "vendor/vision/LICENSE" to "OpenCV-Vision.txt",
        "vendor/rubberband/COPYING" to "Rubber-Band.txt",
        "vendor/libvpx/LICENSE" to "libvpx.txt",
        "vendor/libvpx/PATENTS" to "libvpx-PATENTS.txt",
        "core/crates/panko/src/css/LICENSE" to "GTK-Pango-Color.txt",
        "core/crates/panko/src/css/NOTICE" to "GTK-Pango-Color-NOTICE.txt",
        "core/crates/panko/src/perceptual/material-LICENSE" to "Material-Color-Utilities.txt",
        "core/crates/panko/crates/panko-media/LICENSE-FunDSP" to "FunDSP.txt",
        "editor/crates/ika-icons/catalogs/Fluent-LICENSE" to "Fluent-LICENSE",
        "editor/crates/ika-icons/catalogs/Material-LICENSE" to "Material-LICENSE",
        "editor/crates/ika-icons/catalogs/Libpanel-LICENSE" to "Libpanel-LICENSE",
    ).forEach { (source, name) ->
        from(rootProject.file("../$source")) {
            into("licenses")
            rename { name }
        }
    }
    into(bundledAssetsDirectory)
}
android {
    namespace = "dev.shrimply.app"
    compileSdk = 37
    ndkVersion = "28.2.13676358"
    defaultConfig {
        applicationId = if (nori) "dev.shrimply.app.nori" else "dev.shrimply.app"
        minSdk = 33
        targetSdk = 37
        versionCode = 3
        versionName = appVersion.get()
        ndk { abiFilters += providers.gradleProperty("nativeAbi").orElse("arm64-v8a").get() }
    }
    if (nori) {
        sourceSets["main"].manifest.srcFile(noriHost.resolve("AndroidManifest.xml"))
        sourceSets["main"].kotlin.srcDir(noriHost.resolve("src"))
    }
    buildFeatures { compose = true }
    buildTypes {
        release {
            isMinifyEnabled = false
            if (providers.gradleProperty("devSigning").orNull == "true") {
                signingConfig = signingConfigs.getByName("debug")
            }
        }
    }
    packaging { jniLibs.useLegacyPackaging = false }
    sourceSets["main"].assets.directories.add(bundledAssetsDirectory.get().asFile.path)
}
tasks.named("preBuild") { dependsOn(bundledAssets) }
dependencies {
    // The existing Rust TLS verifier requires its matching Android component.
    val verifierVersion = providers.fileContents(rootProject.layout.projectDirectory.file("../Cargo.lock")).asText.map { lock ->
        Regex("""name = "rustls-platform-verifier-android"\s+version = "([^"]+)"""").find(lock)?.groupValues?.get(1)
            ?: error("rustls-platform-verifier-android is missing from Cargo.lock")
    }
    implementation(verifierVersion.map { "org.rustls:rustls-platform-verifier:$it" })
    implementation("androidx.activity:activity-compose:1.13.0")
    implementation("androidx.window:window:1.5.0")
    implementation("androidx.compose.foundation:foundation:1.12.1")
    implementation("androidx.compose.material3:material3:1.4.0")
}

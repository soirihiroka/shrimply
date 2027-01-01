plugins {
    id("com.android.application")
}
val appVersion = providers.fileContents(rootProject.layout.projectDirectory.file("../../Cargo.toml")).asText.map { manifest ->
    val workspacePackage = manifest.substringAfter("[workspace.package]", "").substringBefore("\n[")
    Regex("""(?m)^version\s*=\s*"([^"]+)"""").find(workspacePackage)?.groupValues?.get(1)
        ?: error("Workspace package version is missing from Cargo.toml")
}
val bundledAssetsDirectory = layout.buildDirectory.dir("generated/bundledAssets")
val bundledAssets = tasks.register<Sync>("bundledAssets") {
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
        from(rootProject.file("../../$source")) {
            into("licenses")
            rename { name }
        }
    }
    into(bundledAssetsDirectory)
}
android {
    namespace = "dev.shrimply.app"
    sourceSets["main"].res.srcDir(rootProject.file("shared-res"))
    sourceSets["main"].kotlin.directories.add(rootProject.file("shared").path)
    compileSdk = 37
    ndkVersion = "28.2.13676358"
    val isDevChannel = providers.gradleProperty("releaseChannel").orElse("").get() == "dev"
    sourceSets["main"].res.srcDir(file(if (isDevChannel) "src/dev/res" else "src/tumbleweed/res"))
    defaultConfig {
        applicationId = if (isDevChannel) "dev.shrimply.app.dev" else "dev.shrimply.app"
        manifestPlaceholders["appLabel"] = if (isDevChannel) "Shrimply Dev" else "Shrimply"
        minSdk = 33
        targetSdk = 37
        versionCode = 11
        versionName = appVersion.get()
        ndk { abiFilters += providers.gradleProperty("nativeAbi").orElse("arm64-v8a").get() }
    }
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
    val verifierVersion = providers.fileContents(rootProject.layout.projectDirectory.file("../../Cargo.lock")).asText.map { lock ->
        Regex("""name = "rustls-platform-verifier-android"\s+version = "([^"]+)"""").find(lock)?.groupValues?.get(1)
            ?: error("rustls-platform-verifier-android is missing from Cargo.lock")
    }
    implementation(verifierVersion.map { "org.rustls:rustls-platform-verifier:$it" })
    implementation("androidx.core:core:1.16.0")
}

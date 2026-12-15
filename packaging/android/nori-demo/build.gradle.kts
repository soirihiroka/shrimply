plugins {
    id("com.android.application")
}

android {
    namespace = "dev.shrimply.nori"
    compileSdk = 37
    defaultConfig {
        minSdk = 33
        targetSdk = 37
        ndk { abiFilters += providers.gradleProperty("nativeAbi").orElse("arm64-v8a").get() }
    }
    sourceSets["main"].res.srcDir(rootProject.file("shared-res"))
    sourceSets["main"].kotlin.directories.add(rootProject.file("shared").path)
    sourceSets["main"].jniLibs.directories.add("build/native")
}

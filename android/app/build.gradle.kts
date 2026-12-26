/*
 * Configuración de compilación del módulo Android `:app` para Pulso Cívico.
 *
 * Propósito y lógica:
 * - Enlaza el proyecto CMake de `native_ui/` (RmlUi 6.2 + FreeType + LunaSVG + nlohmann/json)
 *   junto con las librerías Rust precompiladas en `src/main/jniLibs/{arm64-v8a,armeabi-v7a}/`.
 * - Genera dos flavors/APKs separados (64 bits `arm64-v8a` y 32 bits `armeabi-v7a`) listos
 *   para distribución directa (Uptodown / APK de terceros).
 * - Empaqueta `assets/` del repositorio raíz (UI `.rml`/`.rcss`, scripts Lua, mapas `.glb`/JSON).
 */

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "org.pulsocivico.simulador"
    compileSdk = 36
    ndkVersion = "27.2.12479018"

    defaultConfig {
        applicationId = "org.pulsocivico.simulador"
        minSdk = 24
        targetSdk = 36
        versionCode = 2
        versionName = "0.2.0"

        externalNativeBuild {
            cmake {
                cppFlags += listOf("-std=c++17", "-O2", "-Wall")
                arguments += listOf("-DANDROID_STL=c++_shared")
            }
        }
    }

    flavorDimensions += listOf("abi")
    productFlavors {
        create("arm64") {
            dimension = "abi"
            ndk {
                abiFilters += listOf("arm64-v8a")
            }
        }
        create("arm32") {
            dimension = "abi"
            ndk {
                abiFilters += listOf("armeabi-v7a")
            }
        }
    }

    signingConfigs {
        create("release") {
            val storeFilePath = System.getenv("PULSO_KEYSTORE_PATH")
            if (!storeFilePath.isNullOrBlank()) {
                storeFile = file(storeFilePath)
                storePassword = System.getenv("PULSO_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("PULSO_KEY_ALIAS")
                keyPassword = System.getenv("PULSO_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
            isShrinkResources = false
            val releaseSign = signingConfigs.getByName("release")
            if (releaseSign.storeFile != null) {
                signingConfig = releaseSign
            }
        }
        getByName("debug") {
            isDebuggable = true
        }
    }

    externalNativeBuild {
        cmake {
            path = file("../../native_ui/CMakeLists.txt")
            version = "3.22.1"
        }
    }

    androidResources {
        noCompress += listOf("zst")
    }

    sourceSets {
        getByName("main") {
            assets.srcDirs(layout.buildDirectory.dir("apk_assets"))
            jniLibs.srcDirs("src/main/jniLibs")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    packaging {
        jniLibs {
            useLegacyPackaging = false
        }
        resources {
            excludes += setOf("/META-INF/{AL2.0,LGPL2.1}")
        }
    }
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.7")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
}

val rootAssetsDir = file("../../assets")
val stagedAssetsDir = layout.buildDirectory.dir("apk_assets")
val hasDataPack = file("../../assets/packs/data.tar.zst").exists()
val hasMapPack = file("../../assets/packs/world_political_map.glb.zst").exists()
val hasParliamentPack = file("../../assets/packs/parliament_models.tar.zst").exists()

val prepareApkAssets = tasks.register<Sync>("prepareApkAssets") {
    includeEmptyDirs = false
    from(rootAssetsDir)
    into(stagedAssetsDir)
    if (hasDataPack) {
        exclude("data/**/*.txt", "data/**/*.json")
    }
    if (hasMapPack) {
        exclude("data/map/world_political_map.glb")
    }
    if (hasParliamentPack) {
        exclude("data/parliament/*.glb")
    }
}

tasks.matching { it.name == "preBuild" || (it.name.startsWith("merge") && it.name.endsWith("Assets")) }
    .configureEach {
        dependsOn(prepareApkAssets)
    }

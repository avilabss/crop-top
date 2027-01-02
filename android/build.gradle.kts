import com.android.build.api.dsl.ApplicationExtension
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose.compiler)
}

/** Kinds of processor by Android's name, with Rust's: phones, old and cheap phones, and emulators and Chromebooks. */
val processors = mapOf(
    "arm64-v8a" to "aarch64-linux-android",
    "armeabi-v7a" to "armv7-linux-androideabi",
    "x86_64" to "x86_64-linux-android",
)

/** `-Pprocessors=arm64-v8a` builds for a phone at hand only. */
val wanted = providers.gradleProperty("processors").orNull?.split(',') ?: processors.keys.toList()

/** The app's name and what it is known by. */
val identity = providers.fileContents(layout.projectDirectory.file("../identity.xcconfig")).asText.get().lines()
    .filter { !it.startsWith("//") && " = " in it }
    .associate { line -> line.split(" = ", limit = 2).let { (key, value) -> key to value.trim() } }

/** The key that releases are signed with. Without it, packages are for trying out: a released app can't take their place. */
val key = System.getenv("ANDROID_KEYSTORE")

base { archivesName = "${identity["APP_PROGRAM"]}-${identity["APP_VERSION"]}" + if (key == null) "-trial" else "" }

configure<ApplicationExtension> {
    namespace = "net.avilabs.croptop"
    // The newest there is.
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    ndkVersion = libs.versions.android.ndk.get()
    defaultConfig {
        applicationId = identity["APP_ID"]
        minSdk = 26
        targetSdk = 37
        versionCode = identity["APP_BUILD"]!!.toInt()
        versionName = identity["APP_VERSION"]
        manifestPlaceholders += mapOf("name" to identity["APP_NAME"]!!, "site" to identity["APP_SITE"]!!)
        for (key in listOf("APP_NAME", "APP_SITE", "APP_SOURCE")) buildConfigField("String", key, "\"${identity[key]}\"")
    }
    buildFeatures { buildConfig = true }
    // One package for each kind of processor, and one that installs everywhere.
    splits.abi {
        isEnable = true
        reset()
        include(*wanted.toTypedArray())
        isUniversalApk = true
    }
    packaging.jniLibs {
        // A library brings its part for processors that the core isn't there for. The app would install on them and not start.
        excludes += listOf("armeabi", "mips", "mips64", "x86").map { "lib/$it/**" }
        // Compressed, which halves the download. An app store does that by itself, a page with files to download doesn't.
        useLegacyPackaging = true
    }
    signingConfigs {
        // Made with: keytool -genkeypair -keystore <file> -alias release -keyalg RSA -keysize 4096 -validity 20000 -dname "CN=Avi Labs"
        // It's the only one this app can ever be updated with, so it's strong and holds for 54 years.
        if (key != null) create("release") {
            storeFile = file(key)
            storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
            keyAlias = "release"
            keyPassword = storePassword
        }
    }
    buildTypes {
        release {
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs["debug"]
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "keep.pro")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // A list of the libraries that only Google's store can read. The app has its own, for people.
    dependenciesInfo.includeInApk = false
}

composeCompiler { stabilityConfigurationFiles.add(layout.projectDirectory.file("stable-classes.conf")) }

kotlin { compilerOptions { jvmTarget = JvmTarget.JVM_17 } }

/** Builds the core in app/, writes its Kotlin side, and collects the notices of all libraries. */
abstract class BuildCore : DefaultTask() {
    @get:Internal abstract val core: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:Input abstract val minSdk: Property<Int>
    @get:Input abstract val targets: MapProperty<String, String>
    /** Where crash reports go, instead of to the released apps' server. */
    @get:Input @get:Optional abstract val reportsServer: Property<String>
    @get:Input abstract val kotlinLibraries: ListProperty<String>
    @get:InputFile abstract val apacheLicence: RegularFileProperty
    @get:OutputDirectory abstract val libraries: DirectoryProperty
    @get:OutputDirectory abstract val kotlin: DirectoryProperty
    @get:OutputDirectory abstract val assets: DirectoryProperty
    @get:Inject abstract val commands: ExecOperations
    @get:Inject abstract val files: FileSystemOperations

    init {
        outputs.upToDateWhen { false } // Cargo knows best.
    }

    private fun run(vararg command: String, set: ExecSpec.() -> Unit = {}) {
        commands.exec {
            workingDir(core)
            commandLine(*command)
            set()
        }
    }

    @TaskAction
    fun build() {
        val (folder, all) = core.get().asFile to targets.get().values
        val tools = ndk.get().asFile.resolve("toolchains/llvm/prebuilt").listFiles()!!.single().resolve("bin")
        val cargo = System.getenv("CARGO_HOME") ?: "${System.getProperty("user.home")}/.cargo"
        // One at a time: together, Cargo would give all of them what one needs, and x86's assembler code isn't for the others.
        for (target in all) run("cargo", "build", "--release", "--locked", "-p", "library", "--target", target) {
            reportsServer.orNull?.let { environment("REPORTS_SERVER", it) }
            // The compiler goes by a slightly different name for 32-bit ARM.
            val clang = tools.resolve(target.replace("armv7-", "armv7a-") + "${minSdk.get()}-clang").path
            val name = target.replace('-', '_')
            environment("CC_$name" to clang, "AR_$name" to tools.resolve("llvm-ar").path)
            environment("CARGO_TARGET_${name.uppercase()}_LINKER", clang)
            // The decoder of AVIF asks 32-bit ARM what it can do in a way that Rust hasn't settled yet: github.com/memorysafety/rav1d,
            // lib.rs. This allows it in that library only.
            if (target.startsWith("armv7")) environment("RUSTC_BOOTSTRAP", "rav1d")
            // Otherwise the app carries the names of this computer's folders. The last one that fits counts. Goes together with
            // app/.cargo/config.toml.
            environment("CARGO_TARGET_${name.uppercase()}_RUSTFLAGS", "--remap-path-prefix=${folder.parent}=. --remap-path-prefix=$cargo=cargo")
        }
        // Each keeps the names and lines that crash reports are looked up in. Android's plugin takes them out of the app's copy.
        files.sync {
            for ((processor, target) in targets.get()) from("$folder/target/$target/release/libcroptop.so") { into(processor) }
            into(libraries)
        }
        val library = "$folder/target/${all.first()}/release/libcroptop.so"
        run(
            "cargo", "run", "--quiet", "--locked", "-p", "bindings", "--bin", "kotlin-bindings", "--",
            "generate", "--library", library, "--language", "kotlin", "--no-format", "--out-dir", kotlin.get().asFile.path,
        )
        run("cargo", "run", "--quiet", "--locked", "-p", "bindings", "--bin", "say-so-files", "--", "android", kotlin.get().asFile.path)
        // The same libraries go into all of them, as `cargo tree -p library --target` shows.
        writeNotices(all.first())
    }

    private fun writeNotices(target: String) {
        val notices = assets.get().file("licences.txt").asFile
        run("../tools/licences", target, "library", notices.path)
        // All that Compose brings along is under one licence. Another maker's library has to be looked at first.
        val known = listOf("androidx.", "org.jetbrains", "org.jspecify:", "com.google.guava:listenablefuture:", "net.java.dev.jna:")
        val names = kotlinLibraries.get().distinct().sorted()
        names.find { name -> known.none(name::startsWith) }?.let { throw GradleException("Under which licence is $it?") }
        notices.appendText("\n${"-".repeat(72)}\n\n${names.joinToString("\n")}\n\n${apacheLicence.get().asFile.readText()}")
    }
}

androidComponents {
    onVariants { variant ->
        val buildCore = tasks.register<BuildCore>("buildCoreFor${variant.name.replaceFirstChar(Char::uppercase)}") {
            core = layout.projectDirectory.dir("../app")
            ndk = sdkComponents.ndkDirectory
            minSdk = variant.minSdk.apiLevel
            targets = processors.filterKeys { it in wanted }
            val named = providers.environmentVariable("REPORTS_SERVER")
            reportsServer = if (variant.debuggable) named.orElse("http://127.0.0.1:8090") else named
            kotlinLibraries = variant.runtimeConfiguration.incoming.resolutionResult.rootComponent.map { root ->
                variant.runtimeConfiguration.incoming.resolutionResult.allComponents.filter { it != root }.map { it.id.displayName }
            }
            apacheLicence = layout.projectDirectory.file("licences/apache-2.0.txt")
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildCore, BuildCore::libraries)
        variant.sources.kotlin?.addGeneratedSourceDirectory(buildCore, BuildCore::kotlin)
        variant.sources.assets?.addGeneratedSourceDirectory(buildCore, BuildCore::assets)
    }
}

dependencies {
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.material3)
    implementation(libs.activity.compose)
    implementation(variantOf(libs.jna) { artifactType("aar") })
}

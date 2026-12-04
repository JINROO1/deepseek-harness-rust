// Init script de Gradle: antepone espejos de Maven Central a todos los repositorios.
//
// Motivación: `repo.maven.apache.org` responde con frecuencia `429 Too Many Requests`
// a los runners compartidos de GitHub Actions, y el Gradle Plugin Portal redirige allí
// para los artefactos de Kotlin (buildSrc / plugin `kotlin-dsl`). Con los espejos por
// delante, la resolución sigue funcionando cuando Maven Central limita las peticiones.
//
// Uso:
//   mkdir -p ~/.gradle/init.d && cp scripts/gradle-central-mirrors.init.gradle.kts ~/.gradle/init.d/
//   # o bien: ./gradlew --init-script scripts/gradle-central-mirrors.init.gradle.kts ...

val mirrors = listOf(
    "https://maven-central.storage-download.googleapis.com/maven2",
    "https://cache-redirector.jetbrains.com/repo1.maven.org/maven2",
)

beforeSettings {
    pluginManagement.repositories {
        mirrors.forEach { m -> maven { url = java.net.URI(m) } }
        gradlePluginPortal()
        google()
        mavenCentral()
    }
}

allprojects {
    buildscript.repositories {
        mirrors.forEach { m -> maven { url = java.net.URI(m) } }
    }
    repositories {
        mirrors.forEach { m -> maven { url = java.net.URI(m) } }
    }
}

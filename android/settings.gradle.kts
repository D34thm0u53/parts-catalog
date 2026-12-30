pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}
rootProject.name = "PartsCatalog"
include(":app")

// Community SpacetimeDB SDK, pinned as a git submodule (see README).
includeBuild("spacetimedb-kotlin")

# JNA, which carries calls between Kotlin and the Rust core, finds these by their names and by @FieldOrder.
-keep class com.sun.jna.** { *; }
-keep class * extends com.sun.jna.** { *; }
-keepattributes RuntimeVisibleAnnotations
# Its helpers for desktop windows, which Android doesn't have.
-dontwarn java.awt.**

# For crash reports, which would name only the function otherwise, and not the line.
-keepattributes LineNumberTable,SourceFile

# Release is minified (the toolchain turns on R8 and resource shrinking).
# BoltFFI's jni_glue.c binds Java_mitaoemate_core_Native_* and resolves callback bridges and
# BoltFfiErrorBufferException by exact class/method name via JNI FindClass / GetStaticMethodID.
-keep class mitaoemate.core.Native { *; }
-keep class mitaoemate.core.*Callbacks { *; }
-keep class mitaoemate.core.BoltFfiErrorBufferException { <init>(byte[]); }
# WorkManager persists the worker class name in its database and instantiates it
# reflectively (BackgroundSync.kt: a legacy scheduled job must still resolve after
# an update), so mitaoemate.SyncWorker keeps its exact name and the
# (Context, WorkerParameters) constructor WorkManager looks up.
-keep class mitaoemate.SyncWorker { <init>(android.content.Context, androidx.work.WorkerParameters); }
# AppFunctions (AssistantFunctions.kt): the manifest service is the generated
# mitaoemate.MitaoemateFunctions, and AssistantFunctions' declared methods are the
# entry points the assistant dispatches to, so neither class nor its methods may
# be renamed or shrunk away.
-keep class mitaoemate.MitaoemateFunctions { *; }
-keep class mitaoemate.AssistantFunctions { *; }
# Deobfuscating a minified crash against the mapping needs source/line info kept.
-keepattributes SourceFile,LineNumberTable

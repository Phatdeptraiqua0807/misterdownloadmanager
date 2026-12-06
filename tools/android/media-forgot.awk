# Whether MediaProvider has let go of an uninstalled package's files (tools/android/smoke.sh
# `uninstall_app`): its log, read from just before the uninstall, has its line for that package
# ("Orphaned 1 items belonging to <pkg> on .../external.db") and, after it, the end of that job
# ("End Intent { act=android.intent.action.PACKAGE_FULLY_REMOVED ..."). Exits 0 when both are
# there, 1 when not yet.
#
#   adb logcat -d -T <time> -s MediaProvider:V | awk -v pkg=<package> -f media-forgot.awk
#
# The package's name is matched whole: the release build's com.misterdownloadmanager.android never
# takes the debug build's ...android.debug line, nor the other way round. Tested by
# tools/ci/tests/test_android_smoke.py.

index($0, "items belonging to " pkg " on ") && $0 ~ /Orphaned [0-9]+ items/ { orphaned = 1 }
orphaned && /End Intent \{ act=android\.intent\.action\.PACKAGE_FULLY_REMOVED/ { done = 1 }
END { exit done ? 0 : 1 }

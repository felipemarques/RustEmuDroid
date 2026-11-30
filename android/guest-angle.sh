# Run inside the verified Android 17 Google Play guest, after two lines that
# the client puts before this text: add='...' (packages to draw OpenGL ES
# through ANGLE) and remove='...' (packages whose ANGLE choice is taken back),
# package names separated by spaces (game profiles). ANGLE's package and
# driver settings are parallel comma-separated lists managed by Android.
# Prints "applied" after a change, followed by "+package" for each choice it
# added and "-package" for each one it took back; "unchanged" when nothing had
# to change; nothing when the table was left to its owner or ANGLE is missing.
pkgs_key=angle_gl_driver_selection_pkgs
drivers_key=angle_gl_driver_selection_values
pkgs=$(settings get global "$pkgs_key") || exit 1
drivers=$(settings get global "$drivers_key") || exit 1
old_pkgs=$pkgs
old_drivers=$drivers
[ "$pkgs" = null ] && pkgs=
[ "$drivers" = null ] && drivers=

if [ -n "$pkgs" ] || [ -n "$drivers" ]; then
    # Leave malformed or partially configured tables to their owner.
    [ -n "$pkgs" ] && [ -n "$drivers" ] || exit 0
    case "$pkgs,$drivers" in ,*|*,|*,,*) exit 0 ;; esac
    [ "$(printf %s "$pkgs" | tr -cd ',')" = "$(printf %s "$drivers" | tr -cd ',')" ] || exit 0
fi
[ -r /system/lib64/libEGL_angle.so ] || exit 0
[ "$(pm has-feature android.hardware.vulkan.version 4198400)" = true ] || exit 0

new_pkgs=
new_drivers=
changed=
added=
removed=
rest=$drivers,
for pkg in $(printf %s "$pkgs" | tr ',' ' '); do
    driver=${rest%%,*}
    rest=${rest#*,}
    case " $remove " in
        *" $pkg "*) [ "$driver" = angle ] && { changed=1; removed="$removed $pkg"; continue; } ;;
    esac
    new_pkgs=${new_pkgs:+$new_pkgs,}$pkg
    new_drivers=${new_drivers:+$new_drivers,}$driver
done
for pkg in $add; do
    case ",$new_pkgs," in *,"$pkg",*) continue ;; esac
    new_pkgs=${new_pkgs:+$new_pkgs,}$pkg
    new_drivers=${new_drivers:+$new_drivers,}angle
    changed=1
    added="$added $pkg"
done
[ -n "$changed" ] || { echo unchanged; exit 0; }

report() {
    echo applied
    for pkg in $added; do echo "+$pkg"; done
    for pkg in $removed; do echo "-$pkg"; done
}

# Write the drivers first: while the two lists differ in length Android
# ignores them, so a package never picks up another app's selection.
[ "$(settings get global "$pkgs_key")" = "$old_pkgs" ] &&
    [ "$(settings get global "$drivers_key")" = "$old_drivers" ] || exit 0
if [ -z "$new_pkgs" ]; then
    settings delete global "$drivers_key" >/dev/null &&
        settings delete global "$pkgs_key" >/dev/null || exit 1
    report
    exit 0
fi
settings put global "$drivers_key" "$new_drivers" || exit 1
[ "$(settings get global "$drivers_key")" = "$new_drivers" ] || exit 1
if [ "$(settings get global "$pkgs_key")" = "$old_pkgs" ] &&
   settings put global "$pkgs_key" "$new_pkgs" &&
   [ "$(settings get global "$pkgs_key")" = "$new_pkgs" ]; then
    report
elif [ "$(settings get global "$drivers_key")" = "$new_drivers" ]; then
    if [ "$old_drivers" = null ]; then
        settings delete global "$drivers_key" >/dev/null
    else
        settings put global "$drivers_key" "$old_drivers"
    fi
    exit 1
fi

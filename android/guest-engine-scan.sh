# Run inside Android after three lines that the client puts before this text:
# pkgs='...' (package names separated by spaces; empty: every app the user
# installed), libs='...' (mark:file for each native library to look for, in
# order, the mark one character) and known='...' (mark:dir for install
# folders already looked at, separated by spaces, N for none of the
# libraries). Prints "mark package folder" for each of those packages that
# the user installed: the mark of the first library its installed APKs
# carry, or N. Reads only the list of names at the end of each APK, and no APK
# in a folder that is known: a folder changes with every update.
command -v unzip >/dev/null || exit 0
third=" $(pm list packages -3 | sed -n 's/^package://p' | tr '\n' ' ') "
[ -n "$pkgs" ] || pkgs=$third
for pkg in $pkgs; do
    case $third in *" $pkg "*) ;; *) continue ;; esac
    apks=$(pm path "$pkg" | sed -n 's/^package://p')
    dir=
    for apk in $apks; do
        dir=${apk%/*}
        break
    done
    case $dir in /data/app/*) ;; *) continue ;; esac
    mark=
    for entry in $known; do
        [ "${entry#?:}" = "$dir" ] && { mark=${entry%%:*}; break; }
    done
    if [ -n "$mark" ]; then
        echo "$mark $pkg $dir"
        continue
    fi
    found=N
    for apk in $apks; do
        case $apk in "$dir"/*.apk) ;; *) continue ;; esac
        names=$(unzip -l "$apk" 2>/dev/null)
        for entry in $libs; do
            if printf '%s\n' "$names" | grep -q "/${entry#?:}\$"; then
                found=${entry%%:*}
                break
            fi
        done
        [ "$found" = N ] || break
    done
    echo "$found $pkg $dir"
done
exit 0

# Run inside Android after three lines that the client puts before this text:
# pkgs='...' (package names separated by spaces; empty: every app the user
# installed), lib='...' (the file name of a native library) and known='...'
# (Y:dir or N:dir for install folders already looked at, separated by
# spaces). Prints "Y package folder" for each of those packages whose
# installed APKs carry that library and "N package folder" for the others
# (game profiles). Reads only the list of names at the end of each APK, and
# no APK in a folder that is known: a folder changes with every update.
command -v unzip >/dev/null || exit 0
[ -n "$pkgs" ] || pkgs=$(pm list packages -3 | sed -n 's/^package://p')
for pkg in $pkgs; do
    apks=$(pm path "$pkg" | sed -n 's/^package://p')
    dir=
    for apk in $apks; do
        dir=${apk%/*}
        break
    done
    case $dir in /data/app/*) ;; *) continue ;; esac
    case " $known " in
        *" Y:$dir "*) echo "Y $pkg $dir"; continue ;;
        *" N:$dir "*) echo "N $pkg $dir"; continue ;;
    esac
    found=N
    for apk in $apks; do
        case $apk in "$dir"/*.apk) ;; *) continue ;; esac
        if unzip -l "$apk" 2>/dev/null | grep -q "/$lib\$"; then
            found=Y
            break
        fi
    done
    echo "$found $pkg $dir"
done
exit 0

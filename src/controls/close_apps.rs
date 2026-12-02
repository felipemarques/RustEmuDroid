//! Closing every app in Android's recent apps at once, with the same effect
//! as the **Clear all** at the end of Android's own overview: each card's
//! task leaves the list and Android ends the processes of its app.
//!
//! The list is the one the overview shows: the section "Visible recent
//! tasks" of `dumpsys activity recents`, less the entries marked
//! `isExcluded=true`, which Android lists only while they are in front.
//! Only app tasks are closed: activity type `standard`, or `undefined` for a
//! card Android restored from disk after a restart and has not opened since.
//! Home, the overview and the assistant are other types, and the
//! RustEmuDroid Home task is left alone even when Android lists it as an
//! app. The keyboard, Android's services and persistent processes have no
//! task, so nothing here reaches them.
//!
//! Each card goes the way the overview removes it: Android's `removeTask`,
//! which takes the card out of the list and ends its app's processes.
//! `am stack remove <task>` reaches it from Android 12 on. Android 11's
//! `am stack remove` removes a running root task only and leaves a card
//! restored after a restart, so there the client calls `removeTask` through
//! `service call activity_task 30` (its number in Android 11's
//! `IActivityTaskManager`). Then `am kill` ends what is left in the
//! background of those apps: an app that was in front a moment before is
//! still finishing when its task goes, and Android 11 kept such a process.
//! Android itself keeps a process that runs a foreground service, such as
//! music playing, as it does for **Clear all**.

use crate::ui::i18n::Locale;

/// A card of Android's recent apps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RecentTask {
    pub(super) id: u32,
    /// The app's package, empty when Android did not name it.
    pub(super) package: String,
    /// `activityType` `standard` or `undefined`: an app, not Home, the
    /// overview or the assistant.
    pub(super) app: bool,
    /// `isExcluded=true`: listed only while it is in front; the overview
    /// never shows it as a card.
    pub(super) excluded: bool,
}

impl RecentTask {
    /// A card that "Close all apps" removes.
    pub(super) fn closable(&self) -> bool {
        self.app && !self.excluded && self.package != super::HOME_PACKAGE
    }
}

/// The cards of the overview, most recent first, from `dumpsys activity recents`.
pub(super) fn visible_tasks(dump: &str) -> Vec<RecentTask> {
    let mut tasks = Vec::new();
    let mut current: Option<RecentTask> = None;
    let mut inside = false;
    for line in dump.lines() {
        if !inside {
            inside = line.trim_start().starts_with("Visible recent tasks");
            continue;
        }
        // The section ends at the next heading that starts a line.
        if !line.is_empty() && !line.starts_with(char::is_whitespace) {
            break;
        }
        let text = line.trim();
        if text.starts_with("* RecentTaskInfo") {
            tasks.extend(current.take().filter(|task| task.id != 0));
            current = Some(RecentTask {
                id: 0,
                package: String::new(),
                app: false,
                excluded: false,
            });
            continue;
        }
        let Some(task) = current.as_mut() else {
            continue;
        };
        for token in text.split_whitespace() {
            if let Some(id) = token.strip_prefix("id=") {
                task.id = id.parse().unwrap_or(0);
            } else if let Some(excluded) = token.strip_prefix("isExcluded=") {
                task.excluded = excluded == "true";
            } else if let Some(kind) = token.strip_prefix("activityType=") {
                task.app = matches!(kind, "standard" | "undefined");
            } else if let Some(component) = token
                .strip_prefix("cmp=")
                .or_else(|| token.strip_prefix("realActivity={"))
                && task.package.is_empty()
                && let Some((package, _)) = component.split_once('/')
            {
                task.package = package.to_owned();
            }
        }
    }
    tasks.extend(current.filter(|task| task.id != 0));
    tasks
}

/// Android 11's API level, whose `am stack remove` misses restored cards.
const ANDROID_11: u32 = 30;
/// `removeTask(int)` in Android 11's `IActivityTaskManager`.
const ANDROID_11_REMOVE_TASK: u32 = 30;

/// A package name as Android writes it, safe inside a shell line.
fn plain_package(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
}

/// One shell line that removes the tasks, in the order given, then ends what
/// is left of their apps in the background. `sdk` is the guest's
/// `ro.build.version.sdk`.
pub(super) fn remove_command(tasks: &[&RecentTask], sdk: u32) -> Option<String> {
    if tasks.is_empty() {
        return None;
    }
    let mut steps: Vec<String> = tasks
        .iter()
        .map(|task| {
            if sdk == ANDROID_11 {
                format!(
                    "service call activity_task {ANDROID_11_REMOVE_TASK} i32 {}",
                    task.id
                )
            } else {
                format!("am stack remove {}", task.id)
            }
        })
        .collect();
    let mut packages: Vec<&str> = Vec::new();
    for task in tasks {
        if plain_package(&task.package) && !packages.contains(&task.package.as_str()) {
            packages.push(&task.package);
        }
    }
    steps.extend(
        packages
            .iter()
            .map(|package| format!("am kill --user current {package}")),
    );
    Some(steps.join("; "))
}

/// The closable cards that are still in the overview after the removal.
pub(super) fn left_open<'a>(
    closed: &[&RecentTask],
    after: &'a [RecentTask],
) -> Vec<&'a RecentTask> {
    after
        .iter()
        .filter(|task| task.closable() && closed.iter().any(|gone| gone.id == task.id))
        .collect()
}

pub(super) fn closed_notice(count: usize, locale: Locale) -> String {
    if count == 0 {
        return locale
            .pick(
                "Nenhum aplicativo aberto",
                "No apps were open",
                "No había aplicaciones abiertas",
            )
            .into();
    }
    format!(
        "{} {count}",
        locale.pick(
            "Aplicativos fechados:",
            "Apps closed:",
            "Aplicaciones cerradas:"
        )
    )
}

pub(super) fn left_open_error(left: &[&RecentTask], locale: Locale) -> String {
    let names: Vec<&str> = left
        .iter()
        .map(|task| task.package.as_str())
        .filter(|name| !name.is_empty())
        .collect();
    format!(
        "{} {}",
        locale.pick(
            "O Android manteve abertos:",
            "Android kept these apps open:",
            "Android ha mantenido abiertas:",
        ),
        if names.is_empty() {
            left.len().to_string()
        } else {
            names.join(", ")
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Android 17 Google Play x86_64 with apps open and the overview in front,
    /// as `dumpsys activity recents` printed it (shortened, with a card
    /// restored after a restart, the assistant's, and an Android 11 entry
    /// excluded from the overview added).
    const ANDROID_17: &str = "\
ACTIVITY MANAGER RECENT TASKS (dumpsys activity recents)
mRecentsUid=10196
mRecentsComponent=ComponentInfo{com.google.android.apps.nexuslauncher/com.android.quickstep.RecentsActivity}
  Recent tasks:
  * Recent #0: Task{4f79254 #14 type=recents I=com.google.android.apps.nexuslauncher/com.android.quickstep.RecentsActivity}
    userId=0 effectiveUid=u0a196 mCallingUid=0
  * Recent #1: Task{d65ccf1 #19 type=standard A=10151:com.google.android.dialer}
  * Recent #5: Task{6513778 #9 type=standard A=10235:org.rustemudroid.home}
  Visible recent tasks (most recent first):
  * RecentTaskInfo #0:
    id=19 userId=0 hasTask=true lastActiveTime=178147
    baseIntent=Intent { act=android.intent.action.MAIN cat=[android.intent.category.LAUNCHER] flg=0x10200000 cmp=com.google.android.dialer/.extensions.GoogleDialtactsActivity }
    baseActivity={com.google.android.dialer/com.android.dialer.main.impl.MainActivity}
    topActivity={com.google.android.dialer/com.android.dialer.main.impl.MainActivity}
    isExcluded=false activityType=standard windowingMode=fullscreen supportsMultiWindow=true
    taskDescription { colorBackground=#fffaf8fe colorPrimary=#ff0b57d0 iconRes=/0 iconBitmap=false }
     * RecentTaskInfo #1:
    id=18 userId=0 hasTask=true lastActiveTime=177746
    baseIntent=Intent { act=android.intent.action.MAIN cat=[android.intent.category.LAUNCHER] flg=0x10200000 cmp=com.google.android.contacts/com.android.contacts.activities.PeopleActivity }
    topActivity={com.google.android.permissioncontroller/com.android.permissioncontroller.permission.ui.GrantPermissionsActivity}
    isExcluded=false activityType=standard windowingMode=fullscreen supportsMultiWindow=true
     * RecentTaskInfo #2:
    id=9 userId=0 hasTask=true lastActiveTime=70910
    baseIntent=Intent { act=android.intent.action.MAIN cat=[android.intent.category.HOME] flg=0x10800000 cmp=org.rustemudroid.home/.HomeActivity }
    isExcluded=false activityType=standard windowingMode=fullscreen supportsMultiWindow=true
     * RecentTaskInfo #3:
    id=7 userId=0 hasTask=true lastActiveTime=1000
    baseIntent=Intent { act=android.intent.action.MAIN cat=[android.intent.category.HOME] cmp=com.google.android.apps.nexuslauncher/.NexusLauncherActivity }
    isExcluded=false activityType=home windowingMode=fullscreen supportsMultiWindow=true
     * RecentTaskInfo #4:
    id=16 userId=0 hasTask=false lastActiveTime=169445
    baseIntent=Intent { act=android.intent.action.MAIN flg=0x10200000 }
    realActivity={com.android.settings/com.android.settings.homepage.SettingsHomepageActivity}
    isExcluded=false activityType=standard windowingMode=fullscreen supportsMultiWindow=true
     * RecentTaskInfo #5: 
    id=12 userId=0 hasTask=false lastActiveTime=24063
    baseIntent=Intent { act=android.intent.action.MAIN cat=[android.intent.category.LAUNCHER] cmp=com.google.android.deskclock/com.android.deskclock.DeskClock }
    isExcluded=false activityType=undefined windowingMode=undefined supportsMultiWindow=true
     * RecentTaskInfo #6: 
    id=21 userId=0 hasTask=true lastActiveTime=180000
    baseIntent=Intent { act=android.intent.action.ASSIST cmp=com.google.android.googlequicksearchbox/.Assist }
    isExcluded=false activityType=assistant windowingMode=fullscreen supportsMultiWindow=true
     * RecentTaskInfo #7: 
    id=22 stackId=22 userId=0 hasTask=true lastActiveTime=180100
    baseIntent=Intent { act=android.intent.action.MAIN cmp=com.android.chrome/org.chromium.chrome.browser.firstrun.FirstRunActivity }
    isExcluded=true activityType=standard windowingMode=standard supportsSplitScreenMultiWindow=true
";

    fn task(id: u32, package: &str, app: bool) -> RecentTask {
        RecentTask {
            id,
            package: package.into(),
            app,
            excluded: false,
        }
    }

    #[test]
    fn the_overview_cards_are_read_from_the_visible_section_only() {
        assert_eq!(
            visible_tasks(ANDROID_17),
            [
                task(19, "com.google.android.dialer", true),
                task(18, "com.google.android.contacts", true),
                task(9, "org.rustemudroid.home", true),
                task(7, "com.google.android.apps.nexuslauncher", false),
                // No component in the intent: the task's own activity names it.
                task(16, "com.android.settings", true),
                // Restored from disk after a restart: still an app's card.
                task(12, "com.google.android.deskclock", true),
                task(21, "com.google.android.googlequicksearchbox", false),
                // Android 11 wording; listed only because it was in front.
                RecentTask {
                    excluded: true,
                    ..task(22, "com.android.chrome", true)
                },
            ]
        );
        // Without the section there is nothing to close, never the whole list.
        let before = ANDROID_17.split("  Visible recent tasks").next().unwrap();
        assert!(visible_tasks(before).is_empty());
        assert!(visible_tasks("").is_empty());
        // The section ends at the next heading; an entry without a number is skipped.
        let more = format!(
            "{ANDROID_17}  * RecentTaskInfo #5: \n    userId=0\nNEXT HEADING\n    id=40 activityType=standard\n"
        );
        assert_eq!(visible_tasks(&more).len(), 8);
    }

    #[test]
    fn only_apps_are_closed_never_home_or_the_overview() {
        let tasks = visible_tasks(ANDROID_17);
        let closing: Vec<_> = tasks.iter().filter(|task| task.closable()).collect();
        let ids: Vec<u32> = closing.iter().map(|task| task.id).collect();
        assert_eq!(ids, [19, 18, 16, 12]);
        let kill = "am kill --user current com.google.android.dialer; am kill --user current com.google.android.contacts; am kill --user current com.android.settings; am kill --user current com.google.android.deskclock";
        assert_eq!(
            remove_command(&closing, 37),
            Some(format!(
                "am stack remove 19; am stack remove 18; am stack remove 16; am stack remove 12; {kill}"
            ))
        );
        // Android 11 removes restored cards only through removeTask itself.
        assert_eq!(
            remove_command(&closing, 30),
            Some(format!(
                "service call activity_task 30 i32 19; service call activity_task 30 i32 18; service call activity_task 30 i32 16; service call activity_task 30 i32 12; {kill}"
            ))
        );
        // An unknown level, as when getprop failed: the command of current Androids.
        assert!(
            remove_command(&closing, 0)
                .unwrap()
                .starts_with("am stack remove 19;")
        );
        assert_eq!(remove_command(&[], 37), None);
        // One kill per app, and never a name the shell could read as more.
        let odd = [
            task(1, "com.example.game", true),
            task(2, "com.example.game", true),
            task(3, "x; reboot", true),
            task(4, "", true),
        ];
        let odd: Vec<_> = odd.iter().collect();
        assert_eq!(
            remove_command(&odd, 37).unwrap(),
            "am stack remove 1; am stack remove 2; am stack remove 3; am stack remove 4; am kill --user current com.example.game"
        );
    }

    #[test]
    fn a_card_still_listed_after_the_removal_is_reported() {
        let tasks = visible_tasks(ANDROID_17);
        let closing: Vec<_> = tasks.iter().filter(|task| task.closable()).collect();
        // Everything went: Home's card may stay, it was never asked to close.
        let after = [task(9, "org.rustemudroid.home", true)];
        assert!(left_open(&closing, &after).is_empty());
        // A new app opened meanwhile is not one that was asked to close.
        let after = [
            task(18, "com.google.android.contacts", true),
            task(30, "com.android.chrome", true),
        ];
        let left = left_open(&closing, &after);
        assert_eq!(left, [&after[0]]);
        assert_eq!(
            left_open_error(&left, Locale::EnUs),
            "Android kept these apps open: com.google.android.contacts"
        );
        assert_eq!(
            left_open_error(&[&task(5, "", true)], Locale::PtBr),
            "O Android manteve abertos: 1"
        );
    }

    #[test]
    fn the_notice_is_in_three_languages() {
        assert_eq!(closed_notice(4, Locale::PtBr), "Aplicativos fechados: 4");
        assert_eq!(closed_notice(1, Locale::EnUs), "Apps closed: 1");
        assert_eq!(closed_notice(2, Locale::EsEs), "Aplicaciones cerradas: 2");
        assert_eq!(closed_notice(0, Locale::EnUs), "No apps were open");
        assert_eq!(closed_notice(0, Locale::PtBr), "Nenhum aplicativo aberto");
        assert_eq!(
            closed_notice(0, Locale::EsEs),
            "No había aplicaciones abiertas"
        );
    }
}

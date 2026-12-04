## Що це

omnirig-rs 0.1.3 — порт OmniRig 1.20 (Alex Shovkoplyas, VE3NEA) на Rust. Програми для Windows (логери, WSJT-X, JTDX та інші) працюють з ним так само, як з OmniRig: через COM-об'єкт `OmniRig.OmniRigX` з тими самими GUID і бібліотекою типів. Помилки оригіналу виправлено, а не скопійовано; чим omnirig-rs відрізняється від OmniRig, описано в [docs/deviations.md](https://github.com/CyberDev-space/omnirig-rs/blob/main/docs/deviations.md).

## Що нового

- Налаштування оригінального OmniRig тепер справді переносяться. Поки в omnirig-rs немає власного файлу налаштувань, вона читає `%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`; у 0.1.0–0.1.2 через помилку цього не відбувалося, і програма стартувала з порожніми налаштуваннями обох ригів. Якщо ви вже натискали OK у її вікні, власний файл `%APPDATA%\omnirig-rs\OmniRig.ini` уже є, і програма бере налаштування з нього. Перевірте обидва риги або видаліть цей файл, і omnirig-rs наново візьме налаштування оригіналу.
- Від 0.1.2: коли порт не відкривається, вікно під рядком стану каже чому, наприклад `COM5 is used by RIG 1` чи `There is no COM5 on this computer`. Програми-клієнти, як і від OmniRig, отримують «Port is not available».

## Що завантажити

| Файл | Що це |
|---|---|
| `omnirig-rs-0.1.3-windows-x86-setup.exe` | Інсталятор 32-бітної програми, підходить майже всім. Ставить її в `Program Files (x86)\omnirig-rs`, кладе поруч теку `Rigs` з описами трансиверів і реєструє `OmniRig.OmniRigX` для всіх користувачів там само, де оригінальний OmniRig. Видаляється в «Програмах» Windows. |
| `omnirig-rs-0.1.3-windows-x64-setup.exe` | Інсталятор 64-бітної програми, ставить її в `Program Files\omnirig-rs`. Лише для комп'ютера без оригінального OmniRig: де той зареєстрований, інсталятор зупиниться й порадить 32-бітний. |
| `omnirig-rs-0.1.3-windows-x86-portable.zip` | 32-бітна програма без встановлення: розпакуйте будь-куди й запустіть `omnirig.exe`. |
| `omnirig-rs-0.1.3-windows-x64-portable.zip` | 64-бітна програма без встановлення. Як і 64-бітний інсталятор, лише для комп'ютера без оригінального OmniRig. |
| `SHA256SUMS` | Контрольні суми: `sha256sum -c SHA256SUMS`. |

Потрібна Windows 10 або новіша. Файли не підписані, тож перед першим запуском Windows SmartScreen попередить: «Докладніше» → «Однаково запустити».

Програма працює окремим процесом, тож 32-бітні й 64-бітні програми звертаються до неї через COM однаково, хоч якої вона сама розрядності. 32-бітна omnirig-rs, як і OmniRig 1.20, реєструється там, де оригінал, і заступає його для всіх програм.

Portable-програма нічого не встановлює, але, як і OmniRig, на кожному старті реєструє себе як COM-сервер: для всіх користувачів, якщо запущена від імені адміністратора, інакше для себе. `omnirig.exe /unregserver` цю реєстрацію прибирає.

## Описи трансиверів

172 описи вбудовані в програму і ще лежать файлами в `Rigs` поруч з нею, як в OmniRig. Щоб змінити опис або додати свій, покладіть файл `.ini` у `%APPDATA%\omnirig-rs\Rigs`: він має перевагу над файлом з тим самим ім'ям, і оновлення його не зачепить.

## Налаштування

Налаштування — у `%APPDATA%\omnirig-rs\OmniRig.ini`. Поки цього файлу немає, omnirig-rs читає налаштування встановленого OmniRig (`%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`) і цей файл не змінює.

## Поряд з оригінальним OmniRig

Одночасно працює лише одна з двох програм: кожна на старті шукає іншу. 32-бітна omnirig-rs заступає OmniRig для всіх програм.

Windows тримає COM-сервери для 32-бітних і для 64-бітних програм окремо, і кожна програма реєструється для своєї розрядності. Тож 64-бітна omnirig-rs поряд з оригіналом заступила б його лише для 64-бітних програм, а 32-бітні й далі запускали б OmniRig. Тому 64-бітний інсталятор там не ставиться й радить 32-бітний. Так само кожен інсталятор зупиняється, якщо COM-сервер OmniRig уже зареєстрований для програм іншої розрядності, навіть коли це omnirig-rs іншої розрядності.

Щоб повернутися до оригіналу, видаліть omnirig-rs і один раз запустіть OmniRig: він зареєструється знову.

## Що перевірено

- COM-сервер між двома процесами на Windows: виклики за іменами, як зі скрипта, і через інтерфейси, як зі скомпільованої програми; події; два клієнти одночасно; вікно.
- 32-бітний сервер з 64-бітним клієнтом і 64-бітний сервер з 32-бітним клієнтом.
- Обидва інсталятори: встановлення без діалогів, запуск програми через COM клієнтом іншої розрядності, відмова ставитися поряд з програмою іншої розрядності, видалення без залишків.

Ще не перевірено: справжній трансивер на COM-порту і реальні програми-клієнти поряд з оригінальним OmniRig.

# English

## What this is

omnirig-rs 0.1.3 is the Rust port of OmniRig 1.20 (Alex Shovkoplyas, VE3NEA). Windows programs (loggers, WSJT-X, JTDX and others) work with it as they do with OmniRig: through the COM object `OmniRig.OmniRigX`, with the same GUIDs and type library. The bugs of the original are fixed, not copied; how omnirig-rs differs from OmniRig is described in [docs/deviations.md](https://github.com/CyberDev-space/omnirig-rs/blob/main/docs/deviations.md).

## What is new

- The settings of the original OmniRig are now really taken over. As long as omnirig-rs has no settings file of its own, it reads `%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`; in 0.1.0 to 0.1.2 a bug kept that from happening, and the program started with empty settings for both rigs. If you have pressed OK in its window, its own file `%APPDATA%\omnirig-rs\OmniRig.ini` exists, and the program takes the settings from it. Check both rigs, or delete that file, and omnirig-rs takes the settings of the original again.
- Since 0.1.2: when a port does not open, the window says why under the status line, such as `COM5 is used by RIG 1` or `There is no COM5 on this computer`. Client programs get "Port is not available", as from OmniRig.

## What to download

| File | What it is |
|---|---|
| `omnirig-rs-0.1.3-windows-x86-setup.exe` | The installer of the 32-bit program, right for almost everyone. It puts the program into `Program Files (x86)\omnirig-rs`, the rig descriptions next to it in `Rigs`, and registers `OmniRig.OmniRigX` for all users where the original OmniRig is registered. It is removed in the Apps of Windows. |
| `omnirig-rs-0.1.3-windows-x64-setup.exe` | The installer of the 64-bit program, into `Program Files\omnirig-rs`. Only for a computer without the original OmniRig: where that one is registered, the installer stops and points to the 32-bit one. |
| `omnirig-rs-0.1.3-windows-x86-portable.zip` | The 32-bit program without installing: unpack it anywhere and start `omnirig.exe`. |
| `omnirig-rs-0.1.3-windows-x64-portable.zip` | The 64-bit program without installing. Like the 64-bit installer, only for a computer without the original OmniRig. |
| `SHA256SUMS` | The checksums: `sha256sum -c SHA256SUMS`. |

Windows 10 or newer. The files are not signed, so Windows SmartScreen warns before the first start: "More info" → "Run anyway".

The program runs as a process of its own, so 32-bit and 64-bit programs reach it through COM alike, whatever its own bitness. The 32-bit omnirig-rs, as OmniRig 1.20, is registered where the original is and takes over from it for all programs.

The portable program installs nothing, but like OmniRig it registers itself as the COM server at every start: for all users when it runs as administrator, for the current user otherwise. `omnirig.exe /unregserver` takes that registration away.

## Rig descriptions

The 172 descriptions are built into the program and are also files in `Rigs` next to it, as in OmniRig. To change a description or add one, put the `.ini` file into `%APPDATA%\omnirig-rs\Rigs`: it wins over a file of the same name, and an update does not touch it.

## Settings

The settings are in `%APPDATA%\omnirig-rs\OmniRig.ini`. Until that file exists, omnirig-rs reads the settings of an installed OmniRig (`%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`) and does not change that file.

## Beside the original OmniRig

Only one of the two runs at a time: each looks for the other at start. The 32-bit omnirig-rs takes over from OmniRig for all programs.

Windows keeps the COM servers for 32-bit and for 64-bit programs apart, and each program registers itself for its own bitness. So a 64-bit omnirig-rs beside the original would take over only for 64-bit programs, and 32-bit ones would go on starting OmniRig. That is why the 64-bit installer does not install there and points to the 32-bit one. Likewise, each installer stops if the COM server of OmniRig is registered for programs of the other bitness, even when that is omnirig-rs of the other bitness.

To go back to the original, uninstall omnirig-rs and start OmniRig once: it registers itself again.

## What was tested

- The COM server between two processes on Windows: calls by name, as from a script, and through the interfaces, as from a compiled program; events; two clients at once; the window.
- The 32-bit server with a 64-bit client and the 64-bit server with a 32-bit client.
- Both installers: installing without dialogs, the program started through COM by a client of the other bitness, refusing to install beside the program of the other bitness, uninstalling without leftovers.

Not tested yet: a real transceiver on a COM port, and real client programs side by side with the original OmniRig.

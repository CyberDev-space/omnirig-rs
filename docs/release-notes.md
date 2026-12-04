## Що це

omnirig-rs 0.1.0 — перший випуск порту OmniRig 1.20 (Alex Shovkoplyas, VE3NEA) на Rust. Програми для Windows (логери, WSJT-X, JTDX та інші) працюють з ним так само, як з OmniRig: через COM-об'єкт `OmniRig.OmniRigX` з тими самими GUID і бібліотекою типів. Помилки оригіналу виправлено, а не скопійовано; чим omnirig-rs відрізняється від OmniRig, описано в [docs/deviations.md](https://github.com/CyberDev-space/omnirig-rs/blob/main/docs/deviations.md).

## Що завантажити

| Файл | Що це |
|---|---|
| `omnirig-rs-0.1.0-setup.exe` | Інсталятор, підходить майже всім. Ставить 32-бітну програму в `Program Files (x86)\omnirig-rs`, кладе поруч теку `Rigs` з описами трансиверів і реєструє `OmniRig.OmniRigX` для всіх користувачів. Видаляється в «Програмах» Windows. |
| `omnirig-rs-0.1.0-windows-x86.zip` | Та сама 32-бітна програма без встановлення: розпакуйте й запустіть `omnirig.exe`. |
| `omnirig-rs-0.1.0-windows-x64.zip` | 64-бітна програма. Лише для комп'ютера без оригінального OmniRig: де він встановлений, 32-бітні програми й далі запускатимуть його. |
| `SHA256SUMS` | Контрольні суми: `sha256sum -c SHA256SUMS`. |

Потрібна Windows 10 або новіша. Файли не підписані, тож перед першим запуском Windows SmartScreen попередить: «Докладніше» → «Однаково запустити».

Програма 32-бітна, як і OmniRig 1.20. Вона працює окремим процесом, тож 32-бітні й 64-бітні програми звертаються до неї через COM однаково. Реєструється вона там само, де оригінал, і заступає його для всіх програм.

## Описи трансиверів

172 описи вбудовані в програму і ще лежать файлами в `Rigs` поруч з нею, як в OmniRig. Щоб змінити опис або додати свій, покладіть файл `.ini` у `%APPDATA%\omnirig-rs\Rigs`: він має перевагу над файлом з тим самим ім'ям, і оновлення його не зачепить.

## Налаштування

Налаштування — у `%APPDATA%\omnirig-rs\OmniRig.ini`. Поки цього файлу немає, omnirig-rs читає налаштування встановленого OmniRig (`%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`) і цей файл не змінює.

## Поряд з оригінальним OmniRig

Одночасно працює лише одна з двох програм: кожна на старті шукає іншу. Встановлена omnirig-rs заступає OmniRig для всіх програм. Щоб повернутися до оригіналу, видаліть omnirig-rs і один раз запустіть OmniRig: він зареєструється знову.

## Що перевірено

- COM-сервер між двома процесами на Windows: виклики за іменами, як зі скрипта, і через інтерфейси, як зі скомпільованої програми; події; два клієнти одночасно; вікно.
- 32-бітний сервер з 64-бітним клієнтом.
- Інсталятор: встановлення без діалогів, запуск програми через COM, видалення без залишків.

Ще не перевірено: справжній трансивер на COM-порту і реальні програми-клієнти поряд з оригінальним OmniRig.

# English

## What this is

omnirig-rs 0.1.0 is the first release of the Rust port of OmniRig 1.20 (Alex Shovkoplyas, VE3NEA). Windows programs (loggers, WSJT-X, JTDX and others) work with it as they do with OmniRig: through the COM object `OmniRig.OmniRigX`, with the same GUIDs and type library. The bugs of the original are fixed, not copied; how omnirig-rs differs from OmniRig is described in [docs/deviations.md](https://github.com/CyberDev-space/omnirig-rs/blob/main/docs/deviations.md).

## What to download

| File | What it is |
|---|---|
| `omnirig-rs-0.1.0-setup.exe` | The installer, right for almost everyone. It puts the 32-bit program into `Program Files (x86)\omnirig-rs`, the rig descriptions next to it in `Rigs`, and registers `OmniRig.OmniRigX` for all users. It is removed in the Apps of Windows. |
| `omnirig-rs-0.1.0-windows-x86.zip` | The same 32-bit program without installing: unpack it and start `omnirig.exe`. |
| `omnirig-rs-0.1.0-windows-x64.zip` | The 64-bit program. Only for a computer without the original OmniRig: where it is installed, 32-bit programs go on starting it. |
| `SHA256SUMS` | The checksums: `sha256sum -c SHA256SUMS`. |

Windows 10 or newer. The files are not signed, so Windows SmartScreen warns before the first start: "More info" → "Run anyway".

The program is 32-bit, as OmniRig 1.20 is. It runs as a process of its own, so 32-bit and 64-bit programs reach it through COM alike. It is registered where the original is and takes over from it for all programs.

## Rig descriptions

The 172 descriptions are built into the program and are also files in `Rigs` next to it, as in OmniRig. To change a description or add one, put the `.ini` file into `%APPDATA%\omnirig-rs\Rigs`: it wins over a file of the same name, and an update does not touch it.

## Settings

The settings are in `%APPDATA%\omnirig-rs\OmniRig.ini`. Until that file exists, omnirig-rs reads the settings of an installed OmniRig (`%APPDATA%\Afreet\Products\OmniRig\OmniRig.ini`) and does not change that file.

## Beside the original OmniRig

Only one of the two runs at a time: each looks for the other at start. An installed omnirig-rs takes over from OmniRig for all programs. To go back to the original, uninstall omnirig-rs and start OmniRig once: it registers itself again.

## What was tested

- The COM server between two processes on Windows: calls by name, as from a script, and through the interfaces, as from a compiled program; events; two clients at once; the window.
- The 32-bit server with a 64-bit client.
- The installer: installing without dialogs, the program started through COM, uninstalling without leftovers.

Not tested yet: a real transceiver on a COM port, and real client programs side by side with the original OmniRig.

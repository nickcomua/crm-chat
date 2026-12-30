# The Ukrainian words, for a reader

Written by a machine; a speaker has to read them. Made by the page tests
(`npx vitest run src/words.test.ts -u`): correct `uk.ts`, not this file.
A word in brackets says where a text is used. Forms for one, few, many and
part of a thing are divided by a slash. Last, by network, what the core
says when something fails: that is in `fromRust.uk.json`, and in
`patterns.uk.json` where it has values.

## Account settings: devices

| English | Ukrainian |
| --- | --- |
| Unknown device | Невідомий пристрій |
| This app | Ця програма |
| Last used {when} | Остання активність: {when} |
| logged in {day} | вхід: {day} |
| Not confirmed yet. If this was not you, log it out and change your password. | Ще не підтверджено. Якщо це були не ви, завершіть цей сеанс і змініть пароль. |
| Log out {device}? It will have to log in again to use this account. | Вийти з облікового запису на пристрої «{device}»? Щоб користуватися ним далі, там доведеться ввійти знову. |
| {device} loses this account at once, with anything not sent from it and its secret chats. This cannot be taken back. Log it out? | Пристрій «{device}» одразу втратить цей обліковий запис разом із ненадісланим і секретними чатами. Скасувати це не можна. Вийти? |
| Log out {device} | Вийти на пристрої {device} |
| The other device shows a QR code when it logs in. Scan it with any QR reader and put the link it holds here. Whoever has that link gets into the account, so use only one from your own device. | Під час входу інший пристрій показує QR-код. Відскануйте його будь-яким сканером і вставте сюди посилання з нього. Хто має це посилання, той отримає доступ до облікового запису, тож використовуйте лише посилання зі свого пристрою. |
| Login link | Посилання для входу |
| Let it in | Дозволити вхід |
| The device that shows this code will read and write everything in this account. Is it yours? | Пристрій, який показує цей код, зможе читати й писати все в цьому обліковому записі. Він ваш? |
| Log out all other devices | Вийти на всіх інших пристроях |
| Log out every device but this one? | Вийти на всіх пристроях, крім цього? |
| All of them lose this account at once, with anything not sent from them and their secret chats. This cannot be taken back. Log them all out? | Усі вони одразу втратять цей обліковий запис разом із ненадісланим і секретними чатами. Скасувати це не можна. Вийти на всіх? |
| Log out all | Вийти на всіх |
| Unused devices | Невикористовувані пристрої |
| Log out after | Виходити через |

## Account settings: name, username, birthday

| English | Ukrainian |
| --- | --- |
| Last name | Прізвище |
| A name has at most {limit} characters. | В імені може бути щонайбільше {limit} символів. |
| Save the name | Зберегти ім’я |
| Whoever knows it finds this account without its number. Leave it empty to have none. | Хто його знає, знайде цей обліковий запис без номера. Лишіть поле порожнім, якщо воно вам не потрібне. |
| Whoever knows it finds this account without its number, at {link}. Leave it empty to have none. | Хто його знає, знайде цей обліковий запис без номера за адресою {link}. Лишіть поле порожнім, якщо воно вам не потрібне. |
| Username | Ім’я користувача |
| Save the username | Зберегти ім’я користувача |
| Give up the username {username}? Anyone may take it then. | Відмовитися від імені користувача {username}? Тоді його зможе зайняти будь-хто. |
| Give it up | Відмовитися |
| Birthday | День народження |
| Day | День |
| Year (may be left out) | Рік (необов’язково) |
| Month | Місяць |
| Remove the birthday | Прибрати день народження |
| Save the birthday | Зберегти день народження |
| Colour of the name | Колір імені |
| Colour {number} | Колір {number} |
| Number | Номер |
| It is changed in the network’s own app: a mistake there would lose the account. | Його змінюють у власній програмі мережі: через помилку можна втратити обліковий запис. |

## Account settings: password, e-mail, passkeys

| English | Ukrainian |
| --- | --- |
| Set a password | Установити пароль |
| Change password | Змінити пароль |
| Turn off the password | Вимкнути пароль |
| Recovery e-mail | Пошта для відновлення |
| Forgot password? | Забули пароль? |
| Login e-mail | Пошта для входу |
| If you forget it and have no recovery address, the account can be lost for good. Have you written it down? | Якщо ви його забудете й не матимете адреси для відновлення, обліковий запис можна втратити назавжди. Ви його записали? |
| New password | Новий пароль |
| The same again | Ще раз |
| Hint, seen by whoever logs in | Підказка, її бачить кожен, хто входить |
| It is asked after the login code on every new device. The recovery address gets a code if you forget it. | Його запитують після коду для входу на кожному новому пристрої. Якщо ви його забудете, код надійде на адресу для відновлення. |
| Set password | Установити пароль |
| Set the password without a recovery address? Nobody can bring it back then. | Установити пароль без адреси для відновлення? Тоді його ніхто не зможе відновити. |
| Set this password? Every new login will ask for it. | Установити цей пароль? Його запитуватимуть під час кожного нового входу. |
| The old password stops working at once. | Старий пароль одразу перестане діяти. |
| Password now | Поточний пароль |
| Change the password? Every new login will ask for the new one. | Змінити пароль? Під час кожного нового входу запитуватимуть новий. |
| Without it, whoever can read your login code gets into the account. | Без нього до облікового запису потрапить кожен, хто може прочитати ваш код для входу. |
| Turn the password off? | Вимкнути пароль? |
| The login code alone will open the account. Turn it off? | Для входу вистачатиме самого коду. Вимкнути? |
| A code goes to the new address. Until it is confirmed, the old one stays. | На нову адресу надійде код. Поки її не підтверджено, діє стара. |
| Send the code | Надіслати код |
| Use {email} to recover the password? | Відновлювати пароль через {email}? |
| Whoever reads {email} can replace the password. Is the address right, and yours? | Хто читає {email}, той може замінити пароль. Адреса правильна й ваша? |
| A code went to the recovery address. With it you can set a new password. | На адресу для відновлення надіслано код. З ним можна встановити новий пароль. |
| A code went to {to}. With it you can set a new password. | Код надіслано на {to}. З ним можна встановити новий пароль. |
| Set the new password | Установити новий пароль |
| Replace the forgotten password with this one? | Замінити забутий пароль на цей? |
| Login codes go to this address. The old one works until the new one is confirmed. | На цю адресу надходять коди для входу. Стара діє, поки нову не підтверджено. |
| New login e-mail | Нова пошта для входу |
| Change the login e-mail to {email}? | Змінити пошту для входу на {email}? |
| Without {email} you may not be able to log in again. Is the address right, and yours? | Без {email} ви, можливо, не зможете ввійти знову. Адреса правильна й ваша? |
| A code went to the new address. The login e-mail changes once you enter it. | На нову адресу надіслано код. Пошта для входу зміниться, щойно ви його введете. |
| A code went to {to}. The login e-mail changes once you enter it. | Код надіслано на {to}. Пошта для входу зміниться, щойно ви його введете. |
| Confirm | Підтвердити |
| Enter the code sent to the address. | Введіть код, надісланий на адресу. |
| Enter the code sent to {to}. | Введіть код, надісланий на {to}. |
| It has no recovery address: if you forget it, nobody can bring it back. | Адреси для відновлення немає: якщо ви забудете пароль, його ніхто не зможе відновити. |
| The password is on. | Пароль увімкнено. |
| The password is on. Hint: {hint} | Пароль увімкнено. Підказка: {hint} |
| There is no password: the login code alone opens the account. | Пароля немає: для входу вистачає самого коду. |
| Change recovery e-mail | Змінити пошту для відновлення |
| Add recovery e-mail | Додати пошту для відновлення |
| Send a code to the recovery address? | Надіслати код на адресу для відновлення? |
| The recovery address {to} waits for its code. | Адреса для відновлення {to} чекає на код. |
| Drop the address | Прибрати адресу |
| Change login e-mail | Змінити пошту для входу |
| Each opens the account without a code. New ones are added in the network’s own app. | Кожен відкриває обліковий запис без коду. Нові додають у власній програмі мережі. |
| This account has no passkeys. They are added in the network’s own app. | У цього облікового запису немає ключів доступу. Їх додають у власній програмі мережі. |
| Added {day} | Додано {day} |
| last used {day} | останнє використання: {day} |
| never used | не використовувався |
| Remove the passkey {name}? | Прибрати ключ доступу «{name}»? |
| It will not open the account any more, and cannot be put back from here. Remove it? | Він більше не відкриватиме обліковий запис, і повернути його звідси не можна. Прибрати? |
| Remove the passkey {name} | Прибрати ключ доступу {name} |

## Account settings: privacy

| English | Ukrainian |
| --- | --- |
| Last seen | Час останнього відвідування |
| Online now | Зараз онлайн |
| Profile photo | Фото профілю |
| Finding you by your number | Пошук вас за номером |
| Your name on forwarded messages | Ваше ім’я в пересланих повідомленнях |
| Writing to you first | Хто може написати вам першим |
| Calls | Дзвінки |
| Adding you to groups | Додавання вас до груп |
| Voice and video messages | Голосові та відеоповідомлення |
| Read receipts | Сповіщення про прочитання |
| Stories | Історії |
| Show when you’re online | Показувати, коли ви онлайн |
| Nobody | Ніхто |
| Always allowed | Завжди дозволено |
| Never allowed | Ніколи не дозволено |
| No one is named. | Нікого не вказано. |
| Remove {person} | Прибрати: {person} |
| Name someone | Додати виняток |
| Always *(allowed)* | Завжди |
| Always allow {person} | Завжди дозволяти: {person} |
| Never *(allowed)* | Ніколи |
| Never allow {person} | Ніколи не дозволяти: {person} |
| Ghost mode is on in this app, so it does not show you as online. | У цій програмі ввімкнено режим привида, тож вона не показує, що ви онлайн. |
| They cannot write to you, call you or see when you were last here. | Вони не можуть писати вам, телефонувати й бачити, коли ви були тут востаннє. |
| No one is blocked. | Нікого не заблоковано. |
| Unblock {person} | Розблокувати: {person} |

## Account settings: spam

| English | Ukrainian |
| --- | --- |
| “Not spam” puts a chat back in the chat list. Whoever is in it can write to you again. | «Не спам» повертає чат до списку чатів. Його учасники знову зможуть вам писати. |
| Nothing is held as spam. | У спамі нічого немає. |
| Not spam | Не спам |
| {chat} is not spam | {chat} — не спам |

## Account settings: storage

| English | Ukrainian |
| --- | --- |
| Videos | Відео |
| Small pictures and stickers | Маленькі зображення та стікери |
| Other | Інше |
| Unused for 3 days | Не використане 3 дні |
| Unused for a week | Не використане тиждень |
| Unused for a month | Не використане місяць |
| {what}: the files are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here. | {what}: файли буде видалено з цього пристрою і завантажено знову, коли ви їх відкриєте. Повідомлення лишаться, як і все, що є тільки тут. |
| {what}: the files not opened lately are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here. | {what}: файли, які давно не відкривали, буде видалено з цього пристрою і завантажено знову, коли ви їх відкриєте. Повідомлення лишаться, як і все, що є тільки тут. |
| Clear {what} | Очистити: {what} |
| Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs ({size}). | Очищення ніколи не видаляє того, що є лише на цьому пристрої: збережених видалених повідомлень, збережених самознищуваних медіа та ваших пісень ({size}). |
| Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs. | Очищення ніколи не видаляє того, що є лише на цьому пристрої: збережених видалених повідомлень, збережених самознищуваних медіа та ваших пісень. |
| {files} of files that can be loaded again, {messages} of messages. | {files} — файли, які можна завантажити знову, {messages} — повідомлення. |
| Clear *(what)* | Що очищати |
| Clear all files | Очистити всі файли |
| By kind | За типом |
| By chat | За чатом |
| Nothing. | Нічого. |

## Account settings: the names of the pages

| English | Ukrainian |
| --- | --- |
| Name and username | Ім’я та ім’я користувача |
| Privacy | Приватність |
| Disappearing messages in new chats | Зникомі повідомлення в нових чатах |
| Blocked people | Заблоковані люди |
| Spam | Спам |
| Devices | Пристрої |
| Password and login e-mail | Пароль і пошта для входу |
| Passkeys | Ключі доступу |
| Storage | Сховище |
| The network answered something unexpected. | Мережа відповіла неочікувано. |
| Nobody was found. | Нікого не знайдено. |
| Log in a new device | Увійти на новому пристрої |

## Account settings: timer of new chats

| English | Ukrainian |
| --- | --- |
| For chats that begin from now on, for everyone in them. This app keeps what it received. | Для чатів, які почнуться відтепер, і для всіх їхніх учасників. Ця програма зберігає те, що отримала. |
| Delete messages after | Видаляти повідомлення через |

## Adding a story

| English | Ukrainian |
| --- | --- |
| The network answered something the page cannot read. | Мережа відповіла так, що програма не може це прочитати. |
| Add a photo or video | Додати фото або відео |
| Photo or video of the story | Фото або відео історії |
| Remove the file | Прибрати файл |
| What is new? | Що нового? |
| Words of the story | Текст історії |
| Who sees it | Хто це бачить |
| No contacts on this account yet | У цьому обліковому записі ще немає контактів |
| People who see it | Люди, які це бачать |
| Put up | Опублікувати |

## An account added twice

| English | Ukrainian |
| --- | --- |
| This account was already added; its login was renewed. | Цей обліковий запис уже було додано; його вхід оновлено. |

## App lock

| English | Ukrainian |
| --- | --- |
| {count} s | {count} с |
| {count} min | {count} хв |
| A PIN is 4 to 12 digits. | PIN-код — це від 4 до 12 цифр. |
| The two are not the same. | PIN-коди не збігаються. |
| Too many wrong tries. Wait {time}. | Забагато невдалих спроб. Зачекайте {time}. |
| That is not the code. | Це не той код. |
| That is not the PIN. | Це не той PIN-код. |
| Wait {time} before the next try. | Зачекайте {time} перед наступною спробою. |
| App locked | Програму заблоковано |
| Locked | Заблоковано |
| The saved lock cannot be read, so the app stays shut. Nothing was deleted. The only way in is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost. | Збережене блокування не вдається прочитати, тож програма лишається закритою. Нічого не видалено. Увійти можна, лише якщо самостійно видалити дані програми на цьому пристрої: тоді вона вийде з облікових записів, а те, що є лише тут, наприклад збережені видалені повідомлення, буде втрачено. |
| Recovery code | Код відновлення |
| PIN | PIN-код |
| Unlock | Розблокувати |
| Use fingerprint | Відбиток пальця |
| Use the PIN | Ввести PIN-код |
| Forgot the PIN? | Забули PIN-код? |
| The code was shown when the lock was made. It opens the app and takes the lock away; nothing is deleted. Without the PIN and the code the only way left is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost. | Код було показано, коли створювали блокування. Він відкриває програму й вимикає блокування; нічого не видаляється. Без PIN-коду й цього коду лишається тільки самостійно видалити дані програми на цьому пристрої: тоді вона вийде з облікових записів, а те, що є лише тут, наприклад збережені видалені повідомлення, буде втрачено. |
| As soon as I leave the app | Щойно я виходжу з програми |
| After 1 minute | Через 1 хвилину |
| After 5 minutes | Через 5 хвилин |
| After 1 hour | Через 1 годину |
| Only at the start and by hand | Лише під час запуску та вручну |
| New PIN | Новий PIN-код |
| New PIN again | Новий PIN-код ще раз |
| Save PIN | Зберегти PIN-код |
| Turn off | Вимкнути |
| Write this recovery code down and keep it away from this device. It is the only way in when you forget the PIN, and it is not shown again. | Запишіть цей код відновлення і зберігайте його окремо від пристрою. Якщо ви забудете PIN-код, увійти можна буде лише з ним, і більше його не буде показано. |
| I wrote it down, turn the lock on | Записано, увімкнути блокування |
| App lock | Блокування програми |
| A PIN keeps out someone who picks up this device. It does not encrypt the files on it, and while it is locked, notifications say only that there is a new message. | PIN-код не впустить того, хто візьме цей пристрій у руки. Файлів на ньому він не шифрує. Поки програму заблоковано, сповіщення повідомляють лише про те, що є нове повідомлення. |
| Set a PIN | Установити PIN-код |
| Lock *(when)* | Блокувати |
| Open with fingerprint | Відкривати відбитком пальця |
| Show names and text in notifications while locked | Показувати імена й текст у сповіщеннях, поки заблоковано |
| Lock now | Заблокувати зараз |
| Turn the lock off | Вимкнути блокування |

## Bots

| English | Ukrainian |
| --- | --- |
| The bot answered something unexpected. | Бот відповів неочікувано. |
| The network does not say your phone number. | Мережа не повідомляє вашого номера телефону. |
| This button opens nothing this app can open | Ця кнопка не відкриває нічого, що може відкрити програма |
| Paying is not possible in this app | У цій програмі не можна платити |
| the bot | бот |
| Buttons | Кнопки |
| What {command} takes | Що приймає {command} |
| {name} (needed) | {name} (обов’язково) |
| Commands | Команди |
| Bot keyboard | Клавіатура бота |
| Bot keyboard keys | Клавіші клавіатури бота |
| What can this bot do? | Що вміє цей бот? |
| Close question | Закрити запитання |
| Open this bot’s app? | Відкрити програму цього бота? |
| Open this page? | Відкрити цю сторінку? |
| It is a web page and opens in your browser, outside this app. It may not work there: it is made for Telegram’s own apps. | Це вебсторінка, вона відкриється у вашому браузері, поза цією програмою. Там вона може не працювати: її зроблено для програм самого Telegram. |
| It opens in your browser, outside this app. | Вона відкриється у вашому браузері, поза цією програмою. |
| Open | Відкрити |
| Send your phone number? | Надіслати ваш номер телефону? |
| {title} will see your phone number. | {title} побачить ваш номер телефону. |
| Send | Надіслати |
| The bot says | Бот каже |

## Buttons to the next mention or reaction

| English | Ukrainian |
| --- | --- |
| Go to the next mention | Перейти до наступної згадки |
| Right click: all mentions seen | Права кнопка: усі згадки переглянуто |
| Go to the next reaction to you | Перейти до наступної реакції на ваше повідомлення |
| Right click: all reactions seen | Права кнопка: усі реакції переглянуто |

## Camera

| English | Ukrainian |
| --- | --- |
| Allow the camera to take a photo. | Дозвольте доступ до камери, щоб зробити фото. |
| No camera found. | Камеру не знайдено. |
| Another app is using the camera. | Камеру використовує інша програма. |
| Could not open the camera. | Не вдалося відкрити камеру. |
| Could not record a video. | Не вдалося записати відео. |
| Stop recording | Зупинити запис |
| Record a video | Записати відео |
| Take a photo | Зробити фото |
| Switch camera | Перемкнути камеру |

## Connection, last seen, sizes, days

| English | Ukrainian |
| --- | --- |
| Connecting to proxy… | З’єднання з проксі… |
| Connecting… | З’єднання… |
| Updating… | Оновлення… |
| Paused | Призупинено |
| Logged out. Log in again under Accounts in the menu. | Ви вийшли. Увійдіть знову в розділі «Облікові записи» в меню. |
| This login is in use somewhere else. Restart the app to connect here. | Цей вхід використовується деінде. Перезапустіть програму, щоб під’єднатися тут. |
| This account is temporarily banned. Restart the app when the ban ends. | Цей обліковий запис тимчасово заблоковано. Перезапустіть програму, коли блокування закінчиться. |
| This version of the app is too old to connect. Update the app. | Ця версія програми застаріла й не може під’єднатися. Оновіть програму. |
| The connection was refused. Restart the app to try again. | У з’єднанні відмовлено. Перезапустіть програму, щоб спробувати ще раз. |
| online | онлайн |
| last seen just now | остання активність щойно |
| last seen {count} minutes ago | остання активність {count} хвилину тому / остання активність {count} хвилини тому / остання активність {count} хвилин тому |
| Today | Сьогодні |
| last seen at {time} | остання активність о {time} |
| Yesterday | Учора |
| last seen yesterday at {time} | остання активність учора о {time} |
| last seen {day} at {time} | остання активність: {day} о {time} |
| last seen recently | остання активність нещодавно |
| last seen within a week | остання активність протягом тижня |
| last seen within a month | остання активність протягом місяця |
| last seen a long time ago | остання активність давно |
| not shown: your online status is off | не показано: ваш статус «онлайн» вимкнено |
| online status could not be read | не вдалося прочитати статус «онлайн» |
| {size} B | {size} Б |
| {size} KB | {size} КБ |
| {size} MB | {size} МБ |
| {size} GB | {size} ГБ |
| personal chat | особистий чат |
| group | група |
| channel | канал |

## Contacts: "Me", one's own card

| English | Ukrainian |
| --- | --- |
| Me, {name} | Я, {name} |
| {count} accounts | {count} обліковий запис / {count} облікові записи / {count} облікових записів / {count} облікового запису |
| Address | Адреса |
| {network} tells no username and no number. | {network} не повідомляє ні імені користувача, ні номера. |
| My accounts | Мої облікові записи |
| Tap a username or a number to copy it. | Торкніться імені користувача чи номера, щоб скопіювати. |
| Kept from your own contact | Збережено з вашого власного контакту |
| Photo from {network} | Фото з {network} |
| Only what is ticked goes in. | Буде лише те, що позначено. |
| Only what is ticked goes in. Usernames go as text beside the contact. | Буде лише те, що позначено. Імена користувача надсилаються текстом поруч із контактом. |
| What goes in | Що ввійде |
| Share… | Поділитися… |
| Save as a file | Зберегти як файл |
| Send in a chat… | Надіслати в чат… |

## Contacts: connecting an account

| English | Ukrainian |
| --- | --- |
| Similar names | Схожі імена |
| Everyone | Усі |
| With {name} | Разом із: {name} |
| Connect {name}, {where} | Під’єднати: {name}, {where} |
| Connect an account to {name} | Під’єднати обліковий запис до контакту {name} |
| Whose account is this? | Чий це обліковий запис? |
| Search people | Пошук людей |
| Search contacts | Пошук контактів |
| New contact | Новий контакт |
| Nobody by that name | Нікого з таким ім’ям |
| Profile on {network} | Профіль у {network} |
| Their accounts | Облікові записи цієї людини |
| Contact page | Сторінка контакту |
| Connect to contact | Під’єднати до контакту |

## Contacts: importing, notices

| English | Ukrainian |
| --- | --- |
| The file could not be read. | Не вдалося прочитати файл. |
| {member} has no chat on this account. | {member}: у цьому обліковому записі немає чату. |
| Connected *(people)* | Під’єднано |
| Disconnected *(people)* | Від’єднано |
| Kept as different people | Залишено як різних людей |
| Contacts access is off for this app. Allow it in Android's settings to import the phone's contacts. | Програмі заборонено доступ до контактів. Дозвольте його в налаштуваннях Android, щоб імпортувати контакти телефона. |
| {member} has no chat here yet. | {member}: тут ще немає чату. |
| Import contacts from a file | Імпортувати контакти з файлу |
| Off. On, your contacts' numbers go to {name} to see who is on it. | Вимкнено. Якщо ввімкнути, номери ваших контактів буде передано в {name}, щоб дізнатися, хто там є. |
| {network} could not be asked: {error} | Не вдалося запитати {network}: {error} |
| Your contacts' numbers go to {network}. {count} contacts are on it. | Номери ваших контактів передаються в {network}. Там є {count} контакт. / Номери ваших контактів передаються в {network}. Там є {count} контакти. / Номери ваших контактів передаються в {network}. Там є {count} контактів. / Номери ваших контактів передаються в {network}. Там є {count} контакту. |
| Chats with a person whose accounts are connected show as one row, with their networks to switch between in the chat. | Чати з людиною, чиї облікові записи під’єднано, показано одним рядком; мережу можна перемкнути в чаті. |
| One row per person | Один рядок на людину |
| From the phone: {phone}. From files: {files}. They are sent nowhere unless a switch below is on. | З телефона: {phone}. З файлів: {files}. Їх нікуди не надсилають, доки не ввімкнено перемикач нижче. |
| From the phone: {phone}. From accounts: {accounts}. From files: {files}. They are sent nowhere unless a switch below is on. | З телефона: {phone}. З облікових записів: {accounts}. З файлів: {files}. Їх нікуди не надсилають, доки не ввімкнено перемикач нижче. |
| {count} contacts on this device | {count} контакт на цьому пристрої / {count} контакти на цьому пристрої / {count} контактів на цьому пристрої / {count} контакту на цьому пристрої |
| Read phone contacts again | Прочитати контакти телефона знову |
| Import phone contacts | Імпортувати контакти телефона |
| Save the contacts to a file | Зберегти контакти у файл |
| Forget phone contacts | Забути контакти телефона |
| Forget imported files | Забути імпортовані файли |
| Contacts of {account} | Контакти облікового запису {account} |
| The contacts of its phone are here too, and change as they change there. | Контакти його телефона теж є тут і змінюються разом із ним. |
| Off. On, the contacts of its phone are kept on this device too. | Вимкнено. Якщо ввімкнути, контакти його телефона теж зберігатимуться на цьому пристрої. |
| Find contacts on networks | Пошук контактів у мережах |
| None of your accounts’ networks can look for contacts. | Жодна з мереж ваших облікових записів не вміє шукати контакти. |
| Find contacts on {account} | Шукати контакти через {account} |
| Networks | Мережі |
| Open {member} | Відкрити: {member} |

## Contacts: notices

| English | Ukrainian |
| --- | --- |
| No new contacts: they were all here already | Нових контактів немає: усі вже були тут |
| {count} contacts added | Додано {count} контакт / Додано {count} контакти / Додано {count} контактів / Додано {count} контакту |

## Contacts: the list and the page of each

| English | Ukrainian |
| --- | --- |
| Letters | Літери |
| Go to {letter} | Перейти до {letter} |
| Contacts | Контакти |
| All | Усі |
| {count} possible matches | {count} можливий збіг / {count} можливі збіги / {count} можливих збігів / {count} можливого збігу |
| Nobody yet. The people you write with show here, and the contacts you make or import. | Ще нікого немає. Тут будуть люди, з якими ви листуєтеся, і контакти, які ви створите чи імпортуєте. |
| Close contacts | Закрити контакти |
| Connected by the same number | Під’єднано за однаковим номером |
| Connected by the same email address | Під’єднано за однаковою електронною адресою |
| Connected by name | Під’єднано за іменем |
| Connected by username | Під’єднано за іменем користувача |
| The same number | Той самий номер |
| The same email address | Та сама електронна адреса |
| A similar name | Схоже ім’я |
| A similar username | Схоже ім’я користувача |
| Message *(write)* | Написати |
| Write on {network} | Написати в {network} |
| Call *(verb)* | Набрати |
| Call {number} | Зателефонувати на {number} |
| Edit | Редагувати |
| Edit the contact | Редагувати контакт |
| Disconnect {network} | Від’єднати {network} |
| Accounts | Облікові записи |
| Connect an account | Під’єднати обліковий запис |
| Added here | Додано тут |
| From the phone | З телефона |
| From an account’s phone | З телефона облікового запису |
| From a file | З файлу |
| Copy {value} | Копіювати {value} |
| Numbers and addresses | Номери й адреси |
| In the phone’s contacts | У контактах телефона |
| In the contacts of an account’s phone | У контактах телефона облікового запису |
| From an imported file | З імпортованого файлу |
| Contact entries | Записи контакту |
| Disconnect the entry {name} | Від’єднати запис {name} |
| Open the contact {name} | Відкрити контакт {name} |
| Not the same | Це різні люди |
| Connect *(people)* | Під’єднати |
| Maybe the same person | Можливо, це одна людина |
| Private note | Приватна нотатка |
| Only on this device. Nobody else sees it. | Лише на цьому пристрої. Більше ніхто її не бачить. |
| The change is kept here. The phone’s own contact was not changed: this app may not write to the phone’s contacts. | Зміну збережено тут. Контакт у самому телефоні не змінено: програмі не дозволено записувати в контакти телефона. |
| The change is kept here. The phone’s own contact was not changed: Android does not show it to this app. | Зміну збережено тут. Контакт у самому телефоні не змінено: Android не показує його цій програмі. |
| The change is kept here. The phone’s own contact was not changed: the phone did not take it. | Зміну збережено тут. Контакт у самому телефоні не змінено: телефон її не прийняв. |
| The phone did not delete its contact. | Телефон не видалив свій контакт. |
| Delete the contact | Видалити контакт |
| Copy or share | Копіювати чи поділитися |
| Send as contact card | Надіслати як контакт |
| Edit your name and photo | Ваше ім’я та фото |
| No more possible matches | Можливих збігів більше немає |
| Possible matches | Можливі збіги |
| Connecting is kept on this device and can be undone. Nobody is told. | З’єднання зберігаються на цьому пристрої, і їх можна скасувати. Нікого про це не сповіщають. |
| Me | Я |
| Back | Назад |
| This contact is no longer here. | Цього контакту тут більше немає. |
| Choose somebody to see their contact page | Виберіть людину, щоб побачити сторінку контакту |
| Photo | Фото |
| Name | Ім’я |
| Phone number | Номер телефону |
| Add a number | Додати номер |
| Take the number off | Прибрати номер |
| Email address | Електронна адреса |
| Add an address | Додати адресу |
| Take the address off | Прибрати адресу |
| Save to the phone’s contacts too | Зберегти й у контактах телефона |
| What you change here is changed in the phone’s own contact too. | Те, що ви зміните тут, зміниться й у контакті самого телефона. |
| Delete {name} from the phone’s contacts? Every app loses the contact. | Видалити {name} з контактів телефона? Контакт зникне в усіх програмах. |
| Delete the contact {name}? The name, the note and the connections kept here go. The chats stay. | Видалити контакт {name}? Ім’я, нотатку та з’єднання, збережені тут, буде видалено. Чати залишаться. |
| Delete from the phone | Видалити з телефона |
| Delete here and from the phone | Видалити тут і з телефона |
| Delete here only | Видалити лише тут |
| Delete | Видалити |

## Contacts: what all chats of somebody have, and the file

| English | Ukrainian |
| --- | --- |
| The contacts are saved: {where} | Контакти збережено: {where} |
| Media | Медіа |
| Files | Файли |
| Links | Посилання |
| No photos or videos here yet | Тут ще немає фото й відео |
| No files here yet | Тут ще немає файлів |
| No links here yet | Тут ще немає посилань |
| Photos, files and links | Фото, файли й посилання |
| Could not load these | Не вдалося це завантажити |
| Groups in common | Спільні групи |
| Show all {count} | Показати всі: {count} |
| The file has the names, numbers, addresses and private notes of everyone in your contacts, and it is not locked. Keep it where only you can read it. Another device takes it in with Import. | У файлі імена, номери, адреси й приватні нотатки всіх ваших контактів, і він не захищений. Зберігайте його там, де прочитати його можете лише ви. Інший пристрій прийме його через імпорт. |

## Contacts: where an account is

| English | Ukrainian |
| --- | --- |
| you as {account} | ви як {account} |
| {member} on {network} | {member} у {network} |

## Dates and timers

| English | Ukrainian |
| --- | --- |
| today at {time} | сьогодні о {time} |
| {count} years | {count} рік / {count} роки / {count} років / {count} року |
| {count} months | {count} місяць / {count} місяці / {count} місяців / {count} місяця |
| {count} weeks | {count} тиждень / {count} тижні / {count} тижнів / {count} тижня |
| {count} days | {count} день / {count} дні / {count} днів / {count} дня |
| {count} hours | {count} година / {count} години / {count} годин |
| {count} minutes | {count} хвилина / {count} хвилини / {count} хвилин |
| {count} seconds | {count} секунда / {count} секунди / {count} секунд |
| Off *(timer)* | Вимкнено |

## Deleted messages

| English | Ukrainian |
| --- | --- |
| Close deleted messages | Закрити видалені повідомлення |
| Deleted messages | Видалені повідомлення |
| {count} messages | {count} повідомлення / {count} повідомлень |
| Deleted messages that were seen here, kept on this device only. | Видалені повідомлення, які тут бачили; вони зберігаються лише на цьому пристрої. |
| Could not read the deleted messages | Не вдалося прочитати видалені повідомлення |
| No deleted messages kept for this chat | Для цього чату немає збережених видалених повідомлень |
| Clear deleted messages | Очистити видалені повідомлення |
| Forget these deleted messages and their files on this device? This cannot be undone. | Забути ці видалені повідомлення та їхні файли на цьому пристрої? Скасувати це не можна. |
| Clear | Очистити |
| Clearing… | Очищення… |

## Deleted messages: notices

| English | Ukrainian |
| --- | --- |
| Deleted messages cleared | Видалені повідомлення очищено |
| Could not clear the deleted messages | Не вдалося очистити видалені повідомлення |

## Dice and effects

| English | Ukrainian |
| --- | --- |
| {emoji} rolling | {emoji} котиться |
| Play the effect again | Показати ефект ще раз |

## Editing a photo or video

| English | Ukrainian |
| --- | --- |
| This photo cannot be edited here | Це фото не можна редагувати тут |
| This video cannot be edited here | Це відео не можна редагувати тут |
| This cannot be edited here | Це не можна редагувати тут |
| The edited file could not be made | Не вдалося створити відредагований файл |
| Colour | Колір |
| Size | Розмір |
| Shape | Форма |
| Text on the photo | Текст на фото |
| Crop | Обрізати |
| Draw | Малювати |
| Turn | Повернути |
| Mirror | Віддзеркалити |
| Undo | Скасувати дію |
| This video cannot be trimmed here. | Це відео не можна обрізати тут. |
| Start *(of a video)* | Початок |
| End | Кінець |
| Length {moment} | Тривалість {moment} |
| Cover | Обкладинка |
| Edit photo | Редагувати фото |
| Edit video | Редагувати відео |
| Working… | Обробка… |
| The photo as it will be sent | Фото, яким його буде надіслано |

## Editing a photo: what fails

| English | Ukrainian |
| --- | --- |
| The photo cannot be edited here | Фото не можна редагувати тут |
| The edited photo could not be made | Не вдалося створити відредаговане фото |

## Editing: shapes and colours

| English | Ukrainian |
| --- | --- |
| Free | Довільно |
| Original | Як в оригіналі |
| Square | Квадрат |
| White | Білий |
| Black | Чорний |
| Red | Червоний |
| Orange | Помаранчевий |
| Yellow | Жовтий |
| Green | Зелений |
| Blue | Синій |
| Purple | Фіолетовий |

## Find messages

| English | Ukrainian |
| --- | --- |
| There are no messages here | Тут немає повідомлень |
| Photos and videos | Фото й відео |
| Voice | Голосові |
| This chat | Цей чат |
| All chats | Усі чати |
| Public posts | Публічні дописи |
| Chat | Чат |
| Find messages | Знайти повідомлення |
| Words or #hashtag | Слова або #хештег |
| Find | Знайти |
| Where | Де |
| Kind | Тип |
| From *(date)* | Від |
| From date | Від дати |
| To *(date)* | До |
| To date | До дати |
| Found | Знайдено |
| Searching… | Пошук… |
| Nothing found | Нічого не знайдено |
| That is all | Це все |

## Formatting of text

| English | Ukrainian |
| --- | --- |
| Bold | Жирний |
| Italic | Курсив |
| Underline | Підкреслений |
| Strikethrough | Закреслений |
| Monospace | Моноширинний |
| Spoiler | Прихований текст |
| Quote | Цитата |
| Link | Посилання |
| Formatting | Форматування |
| Link address | Адреса посилання |
| Add link | Додати посилання |
| Cancel the link | Скасувати посилання |

## Forwarding

| English | Ukrainian |
| --- | --- |
| {count} chats | {count} чат / {count} чати / {count} чатів / {count} чату |
| Forwarded to {chats} | Переслано: {chats} |
| Forwarded to {only} | Переслано: {only} |
| Hide the sender | Приховати відправника |
| Leave out captions | Без підписів |
| Add a comment | Додати коментар |
| Comment | Коментар |
| Forward to | Переслати |
| Send to… | Надіслати… |
| Forward {count} messages to… | Переслати {count} повідомлення… / Переслати {count} повідомлень… |
| Forward to… | Переслати… |
| Search chats to forward to | Пошук чатів для пересилання |
| Forward to {chat} | Переслати: {chat} |
| Forward to {chats} | Переслати: {chats} |
| Sending… | Надсилання… |
|  {at} of {all} |  {at} з {all} |
| Sending{count}… | Надсилання{count}… |
| Getting the file{count}… | Отримання файлу{count}… |
| Getting the file{count}… {percent}% | Отримання файлу{count}… {percent}% |
| {failed} of {all} not sent.  | Не надіслано {failed} з {all}.  |
| Forwarding | Пересилання |
| Sent | Надіслано |
| Try again: {chat} | Спробувати ще раз: {chat} |
| Retry | Повторити |

## GIFs

| English | Ukrainian |
| --- | --- |
| GIF saved | GIF збережено |
| Send GIF {number} | Надіслати GIF {number} |
| Remove GIF {number} | Прибрати GIF {number} |
| Saved GIFs | Збережені GIF |
| GIFs found | Знайдені GIF |
| Loading GIFs… | Завантаження GIF… |
| Could not search GIFs | Не вдалося знайти GIF |
| No GIFs found | GIF не знайдено |
| More GIFs | Ще GIF |
| Could not load GIFs | Не вдалося завантажити GIF |
| No saved GIFs. Save one from the menu of a message with a GIF. | Збережених GIF немає. Збережіть GIF через меню повідомлення. |
| Search GIFs | Пошук GIF |

## Ghost mode in one chat

| English | Ukrainian |
| --- | --- |
| As in the whole chat | Як у всьому чаті |
| As in Settings | Як усюди |
| On with {name} | Увімкнено: {name} |
| Off with {name} | Вимкнено: {name} |
| Only in this chat | Лише в цьому чаті |
| this app | ця програма |
| On {names} you two no longer see when the other is online. | {names}: ви двоє більше не бачите, коли інший онлайн. |
| Where {on} shows you online, everybody sees it: only ghost mode in Settings hides that. | Якщо {on} показує вас онлайн, це бачать усі: приховати це може лише режим привида в налаштуваннях. |
|  on {networks} |  у {networks} |
| {name} does not see what you read or play here, or that you type. | {name} не бачить, що ви тут читаєте, відтворюєте чи набираєте. |
| {name} does not see what you read or play, or that you type{where}. {online} | {name} не бачить, що ви читаєте, відтворюєте чи набираєте{where}. {online} |
| {name} sees what you read and play, and that you type{where}, also with ghost mode on in Settings. Your online status still follows Settings. | {name} бачить, що ви читаєте, відтворюєте й набираєте{where}, навіть коли в налаштуваннях увімкнено режим привида. Ваш статус «онлайн» і далі залежить від налаштувань. |
| Ghost mode is on in Settings. | У налаштуваннях режим привида ввімкнено. |
| Ghost mode is off in Settings. | У налаштуваннях режим привида вимкнено. |
| What is chosen here goes before Settings. | Вибране тут важить більше за налаштування. |
| Ghost mode | Режим привида |

## Google Messages: SIM cards

| English | Ukrainian |
| --- | --- |
| SMS and MMS only | Лише SMS і MMS |
| Your phone does not say whether it has RCS | Ваш телефон не каже, чи є в нього RCS |
| SIM card: {sim} | SIM-карта: {sim} |
| From {sim} | З {sim} |
| Change SIM | Змінити SIM |
| This chat stays with this SIM card | Цей чат лишається з цією SIM-картою |
| SIM card | SIM-карта |

## Google Messages: SMS and RCS

| English | Ukrainian |
| --- | --- |
| Sent as text message (SMS/MMS) | Надіслано як текстове повідомлення (SMS/MMS) |
| Sent by RCS | Надіслано через RCS |
| Text message (SMS/MMS) | Текстове повідомлення (SMS/MMS) |
| Message | Повідомлення |
| Text message | Текстове повідомлення |
| RCS message | Повідомлення RCS |
| Your carrier may charge for each one. Turned off, no new one is sent from here; one that already waits for your phone still goes. | Оператор може брати плату за кожне. Якщо вимкнути, нові звідси не надсилатимуться; те, що вже чекає на ваш телефон, усе одно піде. |
| Off, and RCS is off on your phone or not connected yet: this app sends nothing for now. Turn RCS on in Google Messages on the phone. Your carrier may charge for SMS and MMS. | Вимкнено, а RCS на вашому телефоні вимкнено або ще не під’єднано: зараз програма нічого не надсилає. Увімкніть RCS у Google Messages на телефоні. Оператор може брати плату за SMS і MMS. |
| Off: this app sends by RCS only. Your carrier may charge for SMS and MMS. If your phone is set to resend failed RCS messages as text, turn that off there too. | Вимкнено: програма надсилає лише через RCS. Оператор може брати плату за SMS і MMS. Якщо телефон налаштовано повторно надсилати невдалі повідомлення RCS як текстові, вимкніть це й там. |
| Allow SMS and MMS | Дозволити SMS і MMS |
| This sender takes no answers | Цей відправник не приймає відповідей |
| RCS is off on your phone or not connected yet, so this chat would go by SMS or MMS. Your carrier may charge for each message. Turn RCS on in Google Messages on the phone, or allow SMS and MMS here. | RCS на вашому телефоні вимкнено або ще не під’єднано, тож цей чат ішов би через SMS або MMS. Оператор може брати плату за кожне повідомлення. Увімкніть RCS у Google Messages на телефоні або дозвольте SMS і MMS тут. |
| This chat goes by SMS or MMS, which is off. Your carrier may charge for each message. | Цей чат іде через SMS або MMS, а їх вимкнено. Оператор може брати плату за кожне повідомлення. |

## Groups, folders, topics: rights, times, titles

| English | Ukrainian |
| --- | --- |
| People who are not contacts | Люди, яких немає в контактах |
| Groups | Групи |
| Channels | Канали |
| Bots | Боти |
| Leave out muted chats | Без чатів із вимкненим звуком |
| Leave out read chats | Без прочитаних чатів |
| Leave out archived chats | Без архівованих чатів |
| {online} online | {online} онлайн |
| 30 minutes | 30 хвилин |
| 6 hours | 6 годин |
| 12 hours | 12 годин |
| 1 day | 1 день |
| 1 week | 1 тиждень |
| For good | Назавжди |
| 30 days | 30 днів |
| Change the name, photo and description | Змінювати назву, фото й опис |
| Post messages | Публікувати повідомлення |
| Edit the posts of others | Редагувати чужі дописи |
| Add people | Додавати людей |
| Restrict and ban people | Обмежувати й блокувати людей |
| Pin messages | Закріплювати повідомлення |
| Manage topics | Керувати темами |
| Add admins | Додавати адміністраторів |
| Manage calls | Керувати дзвінками |
| Post stories | Публікувати історії |
| Change the tags of others | Змінювати чужі позначки |
| Remain anonymous | Залишатися анонімним |
| Send text messages | Надсилати текстові повідомлення |
| Send photos | Надсилати фото |
| Send videos | Надсилати відео |
| Send files | Надсилати файли |
| Send music *(may)* | Надсилати музику |
| Send voice messages | Надсилати голосові повідомлення |
| Send video messages | Надсилати відеоповідомлення |
| Send stickers and GIFs | Надсилати стікери й GIF |
| Send polls | Надсилати опитування |
| Show link previews | Показувати попередній перегляд посилань |
| Create topics | Створювати теми |
| Send messages | Надсилати повідомлення |
| Off *(slow mode)* | Вимкнено |
| 10 seconds | 10 секунд |
| 30 seconds | 30 секунд |
| 1 minute | 1 хвилина |
| 5 minutes | 5 хвилин |
| Member | Учасник |
| Add people *(button)* | Додати людей |
| What members may do | Що дозволено учасникам |
| Invite links | Посилання-запрошення |
| Requests to join | Запити на вступ |
| Recent actions | Останні дії |
| Clear history | Очистити історію |
| Similar channels | Схожі канали |
| Folder | Папка |
| Quick reply | Швидка відповідь |

## Groups, folders, topics: the windows

| English | Ukrainian |
| --- | --- |
| owner | власник |
| admin | адміністратор |
| restricted | обмежено |
| banned | заблоковано |
| All *(people)* | Усі |
| Admins | Адміністратори |
| Restricted *(people)* | Обмежені |
| Banned *(people)* | Заблоковані |
| {user} (you) | {user} (ви) |
| Change {user} | Змінити: {user} |
| Change | Змінити |
| Which members | Які учасники |
| Nobody here | Тут нікого немає |
| Subscriber | Підписник |
| Restricted | З обмеженнями |
| Banned | Заблоковано |
| What they are here | Роль тут |
| What this admin may do | Що дозволено цьому адміністраторові |
| What they may still do | Що залишається дозволеним |
| For how long | На який час |
| Tag beside the name | Позначка біля імені |
| Remove from channel | Видалити з каналу |
| Remove from group | Видалити з групи |
| People to add | Кого додати |
| Send an invite | Надіслати запрошення |
| Name *(chat)* | Назва |
| Public address (empty: private) | Публічна адреса (порожньо: приватний чат) |
| Slow mode: between two messages of one | Повільний режим: час між двома повідомленнями однієї людини |
| the lasting link | постійне посилання |
| ended | більше не діє |
| ends {day} | діє до: {day} |
| {used} of {limit} came | прийшло {used} з {limit} |
| {used} came | прийшло: {used} |
| an admin lets each in | кожного впускає адміністратор |
| everyone with it comes in | вступити може кожен, хто його має |
| No links yet | Посилань ще немає |
| New link | Нове посилання |
| End *(link)* | Скасувати посилання |
| Make another | Створити інше |
| Nobody can join by this link any more. Go on? | За цим посиланням більше ніхто не зможе приєднатися. Продовжити? |
| How many may come | Скільки людей може прийти |
| Any number | Скільки завгодно |
| Make link | Створити посилання |
| Name (only admins see it) | Назва (її бачать лише адміністратори) |
| As it is: {day} | Як зараз: {day} |
| Coming in | Вступ |
| An admin lets each one in | Кожного впускає адміністратор |
| How many may come (0: any number) | Скільки людей може вступити (0: без обмежень) |
| Nobody asks to join | Запитів на вступ немає |
| Let in | Впустити |
| Turn down | Відхилити |
| Nothing lately | Останнім часом нічого не було |
| What to clear | Що очистити |
| Everything | Усе |
| Some days | Окремі дні |
| Up to and with | До (включно) |
| For whom | Для кого |
| For everyone in it | Для всіх у чаті |
| It goes for everyone, and cannot be brought back. The chat stays. | Історія зникне для всіх, і повернути її не можна. Сам чат залишиться. |
| It cannot be brought back. The chat stays in the list. | Повернути історію не можна. Чат залишиться у списку. |
| No folders yet | Папок ще немає |
| New folder | Нова папка |
| Change {folder} | Змінити: {folder} |
| Up | Вище |
| Down | Нижче |
| No quick replies yet. Keep words you send often, and put them into a message with “/”. | Швидких відповідей ще немає. Збережіть слова, які часто надсилаєте, і вставляйте їх у повідомлення через «/». |
| New quick reply | Нова швидка відповідь |
| Type “/” and the shortcut in an empty message. | Введіть «/» і скорочення в порожньому повідомленні. |
| Change /{shortcut} | Змінити /{shortcut} |
| Shortcut, one word | Скорочення, одне слово |
| Text *(of a quick reply)* | Текст |
| Delete quick reply | Видалити швидку відповідь |
| Delete this quick reply? | Видалити цю швидку відповідь? |
| Folder name | Назва папки |
| Kinds of chat | Види чатів |
| Always in it | Завжди в папці |
| Chats in it | Чати в папці |
| Chats in the folder | Чати в цій папці |
| Delete folder | Видалити папку |
| Delete this folder? Its chats stay. | Видалити цю папку? Її чати залишаться. |
| Share folder | Поділитися папкою |
| Channel name | Назва каналу |
| Topic name | Назва теми |
| Icon | Значок |
| No icon | Без значка |
| Reopen | Відкрити знову |
| Close topic | Закрити тему |
| Subscribers | Підписники |
| Manage members | Керувати учасниками |
| Edit channel | Редагувати канал |
| Edit group | Редагувати групу |
| About the business | Про компанію |
| Opening hours | Години роботи |
| Email | Ел. пошта |
| Website | Сайт |
| Catalogue | Каталог |
| Verified | Підтверджено |
| Premium | Premium |
| Scam | Шахрай |
| Fake | Підробка |
| Chosen chats | Вибрані чати |
| Stop choosing chats | Припинити вибір чатів |
| {count} chosen | Вибрано: {count} |

## Joining a chat, message requests

| English | Ukrainian |
| --- | --- |
| Request sent | Запит надіслано |
| Request to join | Подати запит на вступ |
| Join channel | Приєднатися до каналу |
| Join group | Приєднатися до групи |
| Message requests, {count} | Запити на листування, {count} |
| Message requests | Запити на листування |
| Back to chats | Назад до чатів |
| Accept | Прийняти |
| No message requests | Запитів на листування немає |
| {count} subscribers | {count} підписник / {count} підписники / {count} підписників / {count} підписника |
| Invite link | Посилання-запрошення |
| Channel | Канал |
| Group | Група |
| The channel's admins must approve your request. | Адміністратори каналу мають схвалити ваш запит. |
| The group's admins must approve your request. | Адміністратори групи мають схвалити ваш запит. |
| Joining… | Приєднання… |

## Keyboard shortcuts

| English | Ukrainian |
| --- | --- |
| Search all chats | Шукати в усіх чатах |
| Search in the chat | Шукати в чаті |
| Next chat | Наступний чат |
| Previous chat | Попередній чат |
| Next chat with unread messages | Наступний чат із непрочитаними повідомленнями |
| Previous chat with unread messages | Попередній чат із непрочитаними повідомленнями |
| Close the chat | Закрити чат |
| Folder 2 | Папка 2 |
| Folder 3 | Папка 3 |
| Folder 4 | Папка 4 |
| Folder 5 | Папка 5 |
| Folder 6 | Папка 6 |
| Folder 7 | Папка 7 |
| Folder 8 | Папка 8 |
| Next folder | Наступна папка |
| Previous folder | Попередня папка |
| Mark the chat as read | Позначити чат прочитаним |
| Mute or unmute the chat | Вимкнути або ввімкнути звук чату |
| Pin or unpin the chat | Закріпити або відкріпити чат |
| Archive or unarchive the chat | Архівувати чат або повернути з архіву |
| Delete the chat (asks first) | Видалити чат (спершу запитає) |
| Edit your last message (in an empty message field) | Редагувати своє останнє повідомлення (у порожньому полі) |
| Reply to the message above | Відповісти на повідомлення вище |
| Reply to the message below | Відповісти на повідомлення нижче |
| Attach a file | Прикріпити файл |
| Record a voice message | Записати голосове повідомлення |
| Play or pause | Відтворити або призупинити |
| Close the player | Закрити програвач |
| Previous photo, video or story | Попереднє фото, відео або історія |
| Next photo, video or story | Наступне фото, відео або історія |
| Close what is open on top | Закрити те, що відкрито зверху |
| Keyboard shortcuts | Комбінації клавіш |
| Day or night mode | Денний або нічний режим |
| Minimise the window | Згорнути вікно |
| Close the window | Закрити вікно |
| Quit | Завершити роботу |
| The open chat | Відкритий чат |
| Chosen text in the message field | Вибраний текст у полі повідомлення |
| Viewer | Перегляд медіа |
| App | Програма |
| That key writes text: hold Ctrl or Alt with it | Ця клавіша вводить текст: утримуйте з нею Ctrl або Alt |

## Link preview when writing

| English | Ukrainian |
| --- | --- |
| Link preview | Попередній перегляд посилання |
| No link preview | Без попереднього перегляду посилання |
| Smaller | Менше |
| Larger | Більший |
| Below the text | Під текстом |
| Above the text | Над текстом |
| Send without link preview | Надіслати без попереднього перегляду посилання |

## Link previews

| English | Ukrainian |
| --- | --- |
| Play {site} link here | Відтворити тут посилання {site} |

## Links to chats

| English | Ukrainian |
| --- | --- |
| The network could not complete the request. | Мережа не змогла виконати запит. |

## Locations and the map

| English | Ukrainian |
| --- | --- |
| The map could not be loaded. Check the connection. | Не вдалося завантажити карту. Перевірте з’єднання. |
| Could not stop sharing: {error} | Не вдалося припинити трансляцію: {error} |
| Show on the map: {title} | Показати на карті: {title} |
| Stop sharing | Припинити трансляцію |
| Sharing your live location | Транслюється ваша геопозиція |
| this chat | цей чат |
| Live location in {chat} | Геопозиція наживо: {chat} |
| Stop sharing your live location in {chat} | Припинити трансляцію геопозиції: {chat} |
| Live locations you share | Де ви транслюєте геопозицію |
| Send location | Надіслати місце |
| My location | Моє місце |
| Finding where you are… | Визначаємо, де ви… |
| Name of the place (optional) | Назва місця (необов’язково) |
| Name of the place | Назва місця |
| Send this location | Надіслати це місце |
| Move the map, or tap the target for where you are | Посуньте карту або торкніться прицілу |
| Share live location | Транслювати геопозицію |
| Share live location… | Транслювати геопозицію… |
| Updates as you move, until its time ends | Оновлюється, доки не мине час |
| Share for | Як довго транслювати |
| Share for {time} | Транслювати: {time} |
| Open in maps app | Відкрити в програмі карт |

## Locations: lines

| English | Ukrainian |
| --- | --- |
| 15 minutes | 15 хвилин |
| 1 hour | 1 година |
| 8 hours | 8 годин |
| {minutes} min | {minutes} хв |
| {hours} h | {hours} год |
| {hours} h {minutes} min | {hours} год {minutes} хв |
| {time} left | Лишилося {time} |
| Live location | Геопозиція наживо |
| Sharing ended | Трансляцію завершено |
| Where it started | Де її почато |
| Updated just now | Оновлено щойно |
| Updated {time} ago | Оновлено {time} тому |

## Locations: what fails

| English | Ukrainian |
| --- | --- |
| Location access is off for this app. Allow it in the settings, or pick a point on the map. | Цій програмі не дозволено бачити місцезнаходження. Дозвольте це в налаштуваннях або виберіть точку на карті. |
| Could not find where this device is. Pick a point on the map. | Не вдалося визначити, де цей пристрій. Виберіть точку на карті. |
| This device does not say where it is. Pick a point on the map. | Цей пристрій не повідомляє, де він. Виберіть точку на карті. |

## Login: Slack

| English | Ukrainian |
| --- | --- |
| Slack gives your chats to an app you make in your own workspace. It takes a few minutes, once for each workspace and device. | Slack надає ваші чати застосунку, який ви створюєте у власному робочому просторі. Це забирає кілька хвилин, один раз для кожного простору й пристрою. |
| Make the app on Slack’s page | Створіть застосунок на сторінці Slack |
| : choose your workspace, then Next and Create | : виберіть свій робочий простір, потім Next і Create |
| In Basic Information → App-Level Tokens, generate a token with the scope connections:write and copy it | У Basic Information → App-Level Tokens створіть токен з областю доступу connections:write і скопіюйте його |
| In Install App, install it to your workspace and copy the User OAuth Token | У Install App установіть його у свій робочий простір і скопіюйте User OAuth Token |
| User OAuth Token | User OAuth Token |
| The keys open your Slack chats. They stay on this device: give them to nobody. Some workspaces need an administrator to approve the app. | Ці ключі відкривають ваші чати Slack. Вони лишаються на цьому пристрої: нікому їх не давайте. У деяких робочих просторах застосунок має схвалити адміністратор. |

## Login: Telegram

| English | Ukrainian |
| --- | --- |
| Passkey login is not available in this client. Use the QR code or your phone number. | Вхід за ключем доступу тут недоступний. Скористайтеся QR-кодом або номером телефону. |
| Log in by phone number | Увійти за номером телефону |
| Log in by QR code | Увійти за QR-кодом |
| Log in by passkey | Увійти за ключем доступу |
| Change number | Змінити номер |
| Open Telegram on your phone | Відкрийте Telegram на телефоні |
| Go to Settings → Devices → Add Device | Перейдіть у Налаштування → Пристрої → Під’єднати пристрій (Settings → Devices → Add Device) |
| Point your phone at this screen to confirm login | Наведіть телефон на цей екран, щоб підтвердити вхід |
| Enter your phone number. The country follows its code. | Введіть свій номер телефону. Країна визначається за кодом. |
| Next | Далі |
| Scan with Telegram app on your phone | Відскануйте програмою Telegram на телефоні |
| Enter code | Введіть код |
| Login code | Код для входу |
| Code | Код |
| Enter your e-mail | Введіть свою електронну пошту |
| E-mail address | Адреса електронної пошти |
| Check your e-mail | Перевірте пошту |
| E-mail code | Код із листа |
| Two-step verification | Двоетапна перевірка |
| 2FA password | Пароль двоетапної перевірки |
| Enter your Telegram two-step verification password. | Введіть пароль двоетапної перевірки Telegram. |
| Telegram wants an e-mail address for this account. It sends your login codes there. | Telegram просить електронну адресу для цього облікового запису. Він надсилатиме туди коди для входу. |
| Enter the login code Telegram sent to your e-mail. | Введіть код для входу, який Telegram надіслав на вашу пошту. |
| Enter the login code Telegram sent to {address}. | Введіть код для входу, який Telegram надіслав на {address}. |
| Enter the login code Telegram sent to your app or phone. | Введіть код для входу, який Telegram надіслав у програму або на телефон. |
| Continue | Продовжити |
| Log in by QR Code | Увійти за QR-кодом |
| Sign in to Telegram | Вхід у Telegram |
| Telegram login | Вхід у Telegram |
| Telegram login QR code | QR-код для входу в Telegram |
| Connecting to Telegram… | З’єднання з Telegram… |

## Login: pasting a session

| English | Ukrainian |
| --- | --- |
| TikTok’s key for sending is not in the cookies: it may refuse messages you send from here. | Ключа TikTok для надсилання немає у файлах cookie: він може відхиляти повідомлення, надіслані звідси. |
| Open discord.com in your browser, logged in | Відкрийте discord.com у браузері, де ви ввійшли |
| Press F12, choose Network, then open any chat in Discord | Натисніть F12, виберіть Network, потім відкрийте будь-який чат у Discord |
| Click the request called messages. Under Request Headers, copy the value of authorization | Клацніть запит із назвою messages. У розділі Request Headers скопіюйте значення authorization |
| Discord’s phone app does not show its token: copy it on a computer. | Програма Discord для телефона не показує свого токена: скопіюйте його на комп’ютері. |
| Open {host} in your browser, logged in | Відкрийте {host} у браузері, де ви ввійшли |
| Press F12, choose Network, then reload the page | Натисніть F12, виберіть Network, потім перезавантажте сторінку |
| Right-click the first request to {host} and choose Copy → Copy as cURL | Клацніть правою кнопкою перший запит до {host} і виберіть Copy → Copy as cURL |
| Phone browsers do not show this. Copy it on a computer, or use Firefox with a cookie extension you trust and export the site’s cookies as JSON. | Браузери на телефоні цього не показують. Скопіюйте на комп’ютері або скористайтеся Firefox із розширенням для cookie, якому довіряєте, і експортуйте cookie сайту як JSON. |
| Paste a session | Вставити сеанс |
| Log in on {site}’s page instead | Натомість увійти на сторінці {site} |
| Discord token | Токен Discord |
| Cookies or copied request | Cookie або скопійований запит |
| This gives full access to your account. Paste only your own. | Це дає повний доступ до вашого облікового запису. Вставляйте лише власний. |
| On a computer | На комп’ютері |
| The site’s cookies as JSON or a Cookie header work too. Only what this app needs is kept. | Cookie сайту у форматі JSON або заголовок Cookie теж підійдуть. Зберігається лише те, що потрібне цій програмі. |
| On a phone | На телефоні |
| That browser and this app then share one session. Do not log out there: it ends here too. | Після цього браузер і ця програма користуватимуться одним сеансом. Не виходьте там: сеанс завершиться і тут. |

## Login: the other networks

| English | Ukrainian |
| --- | --- |
| Getting a code from {app}… | Отримання коду від {app}… |
| {app} login QR code | QR-код для входу в {app} |
| Scan with {app} on your phone to link this app. | Відскануйте програмою {app} на телефоні, щоб під’єднати цю програму. |
| Open WhatsApp on your phone | Відкрийте WhatsApp на телефоні |
| Go to Settings → Linked devices → Link a device | Перейдіть у Налаштування → Зв’язані пристрої → Зв’язати пристрій (Settings → Linked devices → Link a device) |
| Point your phone at this screen to scan the code | Наведіть телефон на цей екран, щоб відсканувати код |
| Enter the phone number of your WhatsApp. You get a code to type in WhatsApp there, also when it is on this same phone. | Введіть номер телефону свого WhatsApp. Ви отримаєте код, який треба ввести там у WhatsApp, навіть якщо він на цьому самому телефоні. |
| Code {code} | Код {code} |
| Open WhatsApp on your phone. It may show a notification that asks for the code: tap it, and skip the next step | Відкрийте WhatsApp на телефоні. Він може показати сповіщення із запитом коду: торкніться його й пропустіть наступний крок |
| Go to Settings → Linked devices → Link a device → Link with phone number instead | Перейдіть у Налаштування → Зв’язані пристрої → Зв’язати пристрій → Зв’язати за номером телефону (Settings → Linked devices → Link a device → Link with phone number instead) |
| Type this code there | Введіть там цей код |
| A code lasts about three minutes, then a new one comes by itself. | Код діє приблизно три хвилини, потім сам з’являється новий. |
| Open Signal on your phone | Відкрийте Signal на телефоні |
| Go to Settings → Linked devices → Link a new device | Перейдіть у Налаштування → Зв’язані пристрої → Зв’язати новий пристрій (Settings → Linked devices → Link a new device) |
| Point your phone at this screen, and choose not to transfer messages | Наведіть телефон на цей екран і виберіть не переносити повідомлення |
| Older messages stay on your phone: only new ones appear here. A code lasts 90 seconds, then a new one comes by itself. | Старіші повідомлення лишаються на телефоні: тут з’являються лише нові. Код діє 90 секунд, потім сам з’являється новий. |
| If Signal is on another phone, scan this code there: Settings → Linked devices → Link a new device | Якщо Signal на іншому телефоні, відскануйте цей код там: Налаштування → Зв’язані пристрої → Зв’язати новий пристрій (Settings → Linked devices → Link a new device) |
| If it is on this phone, take a second device with a camera: a phone, a tablet or a laptop | Якщо він на цьому телефоні, візьміть другий пристрій із камерою: телефон, планшет або ноутбук |
| Find Link a new device in Signal first, then come back here for a fresh code | Спершу знайдіть у Signal «Зв’язати новий пристрій» (Link a new device), потім поверніться сюди по свіжий код |
| Photograph this code with the second device, and scan that photo with Signal within 90 seconds | Сфотографуйте цей код другим пристроєм і протягом 90 секунд відскануйте те фото в Signal |
| Choose not to transfer messages, and come straight back here | Виберіть не переносити повідомлення й одразу поверніться сюди |
| Signal cannot scan the screen it is on, and takes no link or saved picture. Older messages stay on your phone: only new ones appear here. | Signal не може відсканувати екран, на якому він сам, і не приймає ні посилання, ні збереженого зображення. Старіші повідомлення лишаються на телефоні: тут з’являються лише нові. |
| Log in to {site} in the window that opened. | Увійдіть у {site} у вікні, що відкрилося. |
| Opening {site}’s login page… | Відкривається сторінка входу {site}… |
| You give your password to {site} only. The window closes once you are in, and your chats load here: that can take a minute. | Свій пароль ви вводите лише на сайті {site}. Вікно закриється, щойно ви ввійдете, і тут завантажаться ваші чати: це може тривати близько хвилини. |
| Getting a code from Discord… | Отримання коду від Discord… |
| Scan a QR code with Discord on your phone. | Відскануйте QR-код програмою Discord на телефоні. |
| Discord login QR code | QR-код для входу в Discord |
| Scan with Discord on your phone to log in here. | Відскануйте програмою Discord на телефоні, щоб увійти тут. |
| Open Discord on your phone | Відкрийте Discord на телефоні |
| Go to Settings → Scan QR Code | Перейдіть у Налаштування → Сканувати QR-код (Settings → Scan QR Code) |
| Point your phone at this screen and confirm the login | Наведіть телефон на цей екран і підтвердьте вхід |
| Discord’s own checks, such as a code from your authenticator app or a captcha, appear in that window. | Власні перевірки Discord, як-от код із програми автентифікації чи капча, з’являються в тому вікні. |
| The login did not finish. | Вхід не завершено. |
| Your phone keeps one website connected at a time: Messages for web, or this app on another device. As a tablet, this app works beside it; that is not yet tried with a real phone. | Телефон тримає під’єднаним лише один вебсайт: Messages для вебу або цю програму на іншому пристрої. Як планшет ця програма працює поряд із ним; зі справжнім телефоном це ще не перевірено. |
| Opening Google’s login page… | Відкривається сторінка входу Google… |
| Log in to Google in the window that opened. | Увійдіть у Google у вікні, що відкрилося. |
| On your Android phone, open Google Messages, tap your picture, then Device pairing, and choose your Google account | На телефоні Android відкрийте Google Messages, торкніться свого зображення, потім «Підключення пристрою» (Device pairing) і виберіть свій обліковий запис Google |
| Log in to that same account, and no other, in the window | Увійдіть у вікні саме в той обліковий запис і в жоден інший |
| Google then opens its Messages page and checks that a person is there. If the window asks for it, click once on an empty place in that page, and pair nothing in it | Далі Google відкриє свою сторінку Messages і перевірить, що там людина. Якщо вікно про це попросить, клацніть один раз на порожньому місці тієї сторінки й нічого на ній не під’єднуйте |
| Pick on your phone the emoji that appears here | Виберіть на телефоні емодзі, який з’явиться тут |
| You give your password to Google only. This app keeps the login, which opens your whole Google account, on this device. If Google says that this browser or app may not be secure, it does not allow the login here. | Свій пароль ви вводите лише на сайті Google. Ця програма зберігає вхід, який відкриває весь ваш обліковий запис Google, на цьому пристрої. Якщо Google повідомляє, що цей браузер або програма може бути небезпечною, він не дозволяє вхід тут. |
| If Google’s window is still open, click once on an empty place in its page. Google checks there that a person is logging in, and the window then closes by itself. | Якщо вікно Google ще відкрите, клацніть один раз на порожньому місці його сторінки. Google перевіряє, що входить людина, після чого вікно закриється саме. |
| Waiting for your phone… | Очікування телефону… |
| Keep it on and connected, and open Google Messages on it. | Тримайте його ввімкненим і під’єднаним до мережі та відкрийте на ньому Google Messages. |
| If it is this same phone, wait here for the emoji first. | Якщо це той самий телефон, спершу дочекайтеся тут емодзі. |
| Open Google Messages on your phone and tap this emoji. | Відкрийте Google Messages на телефоні й торкніться цього емодзі. |
| If it is this same phone, remember the emoji, switch to Google Messages, tap it there, and come back here. You have five minutes. | Якщо це той самий телефон, запам’ятайте емодзі, перейдіть у Google Messages, торкніться його там і поверніться сюди. У вас є п’ять хвилин. |
| Your phone will list this app as a tablet, so Messages for web can stay open beside it. Not yet tried with a real phone. | Телефон покаже цю програму як планшет, тож Messages для вебу може лишатися відкритим поряд. Зі справжнім телефоном це ще не перевірено. |
| Use a QR code instead | Натомість скористатися QR-кодом |
| Link with a phone number instead | Натомість під’єднати за номером телефону |
| Log in with email or phone instead | Натомість увійти за поштою чи телефоном |
| Log in as a tablet | Увійти як планшет |
| Log in as a website | Увійти як вебсайт |
| Log in as a website instead | Натомість увійти як вебсайт |
| I also use Messages for web: log in as a tablet instead | Я також користуюся Messages для вебу: увійти як планшет |
| Use your email or phone and password. Continuing with Google, Microsoft or Apple does not work here. | Скористайтеся поштою чи телефоном і паролем. Вхід через Google, Microsoft або Apple тут не працює. |
| Use your email, phone or username and password. Continuing with Google or Apple does not work here. | Скористайтеся поштою, телефоном чи іменем користувача й паролем. Вхід через Google або Apple тут не працює. |
| Use a QR code, or your phone, email or username. Continuing with Google, Facebook or Apple does not work here. | Скористайтеся QR-кодом або телефоном, поштою чи іменем користувача. Вхід через Google, Facebook або Apple тут не працює. |
| Available in the desktop and Android apps | Доступно в програмах для комп’ютера й Android |
| The {network} login arrives with its client. | Вхід у {network} з’явиться разом із його клієнтом. |
| Experimental: not yet tested with a real account | Експериментально: ще не перевірено зі справжнім обліковим записом |
| Experimental | Експериментально |
| Other networks | Інші мережі |
| Choose the network of the account. | Виберіть мережу облікового запису. |

## Media behind a link

| English | Ukrainian |
| --- | --- |
| Downloading… | Завантаження… |
| Downloading… {percent}% | Завантаження… {percent}% |
| Downloaded media | Завантажені медіа |
| Album of {count} | Альбом: {count} |
| Play from {site} | Відтворити з {site} |
| Play or download from {site} | Відтворити або завантажити з {site} |
| Play / Download | Відтворити / Завантажити |

## Media that goes after a look

| English | Ukrainian |
| --- | --- |
| Keep in the chat | Лишити в чаті |
| View once | Один перегляд |
| {count} seconds after opening | Через {count} секунду після відкриття / Через {count} секунди після відкриття / Через {count} секунд після відкриття |

## Members of a group

| English | Ukrainian |
| --- | --- |
| Owner | Власник |
| Admin | Адміністратор |
| Members | Учасники |
| Could not load the members | Не вдалося завантажити учасників |
| No members | Учасників немає |

## Menus, questions, search in a chat

| English | Ukrainian |
| --- | --- |
| Message menu | Меню повідомлення |
| React | Відреагувати |
| Fewer reactions | Менше реакцій |
| More reactions | Більше реакцій |
| React {emoji} | Відреагувати {emoji} |
| Reactions | Реакції |
| Reply | Відповісти |
| Quote and reply | Цитувати й відповісти |
| Retract vote | Забрати голос |
| Stop poll | Зупинити опитування |
| Copy text | Копіювати текст |
| Profile of {name} | Профіль: {name} |
| Hide translation | Приховати переклад |
| Translate | Перекласти |
| Save to device | Зберегти на пристрій |
| Add to library | Додати до бібліотеки |
| Add link to library | Додати посилання до бібліотеки |
| Open full screen | Відкрити на весь екран |
| View sticker pack | Переглянути набір стікерів |
| Save GIF | Зберегти GIF |
| Save sticker | Зберегти стікер |
| Replace the file | Замінити файл |
| Replace the photo or video | Замінити фото або відео |
| Who read it | Хто прочитав |
| Read by | Прочитали |
| Unpin | Відкріпити |
| Pin | Закріпити |
| Remove star | Зняти зірку |
| Star | Позначити зіркою |
| Forward | Переслати |
| Keep | Залишити |
| Start a thread | Почати гілку |
| Select | Вибрати |
| Messages from {sender} | Повідомлення від {sender} |
| Details | Подробиці |
| Delete messages | Видалити повідомлення |
| Delete message | Видалити повідомлення |
| Delete {count} messages | Видалити {count} повідомлення / Видалити {count} повідомлень |
| {network} deletes only your own messages. | {network} видаляє лише ваші власні повідомлення. |
| Are you sure you want to delete these messages? | Справді видалити ці повідомлення? |
| Are you sure you want to delete this message? | Справді видалити це повідомлення? |
| It came with another file, and {network} deletes only both together. | Воно надійшло разом з іншим файлом, і {network} видаляє їх лише разом. |
| It came with {count} other files, and {network} deletes only all of them together. | Воно надійшло разом із {count} іншим файлом, і {network} видаляє їх лише разом. / Воно надійшло разом із {count} іншими файлами, і {network} видаляє їх лише разом. / Воно надійшло разом із {count} іншого файлу, і {network} видаляє їх лише разом. |
| On {network} it goes for everyone. | У {network} його буде видалено для всіх. |
| They are deleted for you only. | Їх буде видалено лише для вас. |
| It is deleted for you only. | Його буде видалено лише для вас. |
| Also delete for {chat} | Видалити також для співрозмовника: {chat} |
| Delete for everyone | Видалити для всіх |
| Are you sure you want to leave {title}? | Справді вийти з «{title}»? |
| Are you sure you want to delete all messages in Saved Messages? | Справді видалити всі повідомлення у «Збережених повідомленнях»? |
| Are you sure you want to delete the chat with {title}? | Справді видалити чат «{title}»? |
| As {account} | Як {account} |
| As all my accounts in it | Як усі мої акаунти в ньому |
| Also delete for {title} | Видалити також для співрозмовника: {title} |
| Are you sure you want to log out? | Справді вийти з облікового запису? |
| {name} was added twice. Remove this login? The other one stays, with its chats. | {name}: додано двічі. Прибрати цей вхід? Інший лишиться разом зі своїми чатами. |
| Remove {name} from this app? Its chats here go with it. | Прибрати {name} з цієї програми? Чати, що є тут, буде теж прибрано. |
| Are you sure you want to log out of {name}? | Справді вийти з {name}? |
| Removing… | Прибирання… |
| Logging out… | Вихід… |
| Move up | Перемістити вгору |
| Move down | Перемістити вниз |
| Unarchive | Повернути з архіву |
| Archive | До архіву |
| View profile | Відкрити профіль |
| Mark as read | Позначити прочитаним |
| Mark as unread | Позначити непрочитаним |
| Choose | Вибрати |
| Chat actions | Дії з чатом |
| Sticker {emoji} | Стікер {emoji} |
| Recent | Нещодавні |
| Emoji | Емодзі |
| Emoji sections | Розділи емодзі |
| Emoji and stickers | Емодзі та стікери |
| Stickers | Стікери |
| Sticker pack | Набір стікерів |
| Loading stickers… | Завантаження стікерів… |
| Remove {count} stickers | Прибрати {count} стікер / Прибрати {count} стікери / Прибрати {count} стікерів / Прибрати {count} стікера |
| Add {count} stickers | Додати {count} стікер / Додати {count} стікери / Додати {count} стікерів / Додати {count} стікера |
| Starting… | Початок… |
| {done} of {count} chats | {done} з {count} чату / {done} з {count} чатів |
| All {count} chats downloaded | Завантажено {count} чат / Завантажено всі {count} чати / Завантажено всі {count} чатів / Завантажено всі {count} чату |
| Downloaded {count} | Завантажено {count} |
| Downloaded {count} · waiting {wait} s, as Telegram asked | Завантажено {count} · очікування {wait} с, як просить Telegram |
| Downloaded {count} · {current} | Завантажено {count} · {current} |
| Loading messages… {loaded} of about {total} | Завантаження повідомлень… {loaded} з приблизно {total} |
| Loading messages… {loaded} | Завантаження повідомлень… {loaded} |
| Going to the first message | Перехід до першого повідомлення |
| Messages loaded | Завантажені повідомлення |
| Telegram asked to wait {wait} s before more. | Telegram просить зачекати {wait} с, перш ніж продовжити. |
| Dismiss | Прибрати |
| Connection | З’єднання |
| Edit message | Редагування повідомлення |
| Reply to yourself | Відповідь собі |
| Reply to {name} | Відповідь: {name} |
| Replying | Відповідь |
| Editing | Редагування |
| Reply options | Параметри відповіді |
| Cancel reply | Скасувати відповідь |
| Cancel editing | Скасувати редагування |
| {emoji} Sticker | Стікер {emoji} |
| Press Enter | Натисніть Enter |
| Could not search | Не вдалося виконати пошук |
| No results | Немає результатів |
| No results on this device | На цьому пристрої немає результатів |
| {at} of {all} | {at} з {all} |
| Search members | Пошук учасників |
| Search this chat | Пошук у цьому чаті |
| Search on this device | Пошук на цьому пристрої |
| Search messages | Пошук повідомлень |
| Go to a day | Перейти до дня |
| More search options | Інші параметри пошуку |
| Older result | Старіший результат |
| Newer result | Новіший результат |
| Close search | Закрити пошук |
| Selected messages | Вибрані повідомлення |
| Cancel selection | Скасувати вибір |
| {count} messages *(selected)* | Вибрано: {count} |
| Forward selected | Переслати вибрані |
| Delete selected | Видалити вибрані |

## Message details: the rows

| English | Ukrainian |
| --- | --- |
| {count} h | {count} год |
| Edited | Відредаговано |
| yes | так |
| Deleted | Видалено |
| in {network} · kept here | у {network} · збережено тут |
| Message ID | ID повідомлення |
| From *(sender)* | Відправник |
| Sender ID | ID відправника |
| Signed | Підпис |
| Chat ID | ID чату |
| Forwarded from | Переслано від |
| Originally sent | Перше надсилання |
| Views | Перегляди |
| Forwards | Пересилання |
| Replies | Відповіді |
| Self-destructs | Самознищення |
| once viewed | після перегляду |
| {time} after opening | {time} після відкриття |
| Auto-deletes in | Автовидалення через |
| File name | Назва файлу |
| Type | Тип |
| Dimensions | Розміри |
| Duration | Тривалість |

## Message details: the window

| English | Ukrainian |
| --- | --- |
| Close details | Закрити подробиці |
| Message details | Подробиці повідомлення |
| Copy {row} | Копіювати: {row} |
| Asking Telegram… | Запит до Telegram… |
| The timer of this message ran out; this is the copy kept here. | Час цього повідомлення вийшов; це копія, збережена тут. |
| This message was deleted; this is the copy kept here. | Це повідомлення видалено; це копія, збережена тут. |
| Copy link | Копіювати посилання |
| Copy ID | Копіювати ID |

## Messages in a chat

| English | Ukrainian |
| --- | --- |
| Its disappearing timer ran out; kept here | Час зникнення минув; повідомлення збережено тут |
| expired | час минув |
| deleted | видалено |
| Starred | Із зіркою |
| edited | змінено |
| {count} views | {count} перегляд / {count} перегляди / {count} переглядів / {count} перегляду |
| Forwarded | Переслано |
| a hidden user | прихований користувач |
| Go to the original message from {name} | Перейти до оригінального повідомлення: {name} |
| Forwarded from {name} | Переслано від: {name} |
| Reply to {name}: {text} | Відповідь ({name}): {text} |
| a message | повідомлення |
| Hide earlier versions | Сховати попередні версії |
| Edited · show the original | Змінено · показати оригінал |
| Edited · show {count} earlier versions | Змінено · показати {count} попередню версію / Змінено · показати {count} попередні версії / Змінено · показати {count} попередніх версій / Змінено · показати {count} попередньої версії |
| Earlier versions | Попередні версії |
| Translation | Переклад |
| Translating… | Перекладається… |
| This message could not be translated. | Не вдалося перекласти це повідомлення. |
| There is nothing to translate here. | Тут нічого перекладати. |
| Custom emoji | Власний емодзі |
| {what} (not shown in this app yet) | {what} (ця програма ще не показує такого) |
| Not sent: {reason}. | Не надіслано: {reason}. |
| Retry sending | Надіслати ще раз |
| Delete unsent message | Видалити ненадіслане повідомлення |
| Unread messages | Непрочитані повідомлення |
| Deselect message | Зняти вибір із повідомлення |
| Select message | Вибрати повідомлення |
| Loading messages | Завантаження повідомлень |
| Loading messages… | Завантаження повідомлень… |
| This group is end-to-end encrypted. The app cannot read such groups yet. | Цю групу захищено наскрізним шифруванням. Програма ще не вміє читати таких груп. |
| Could not load messages | Не вдалося завантажити повідомлення |
| This chat is end-to-end encrypted. Its earlier messages are not on this device; new ones show here. | Цей чат захищено наскрізним шифруванням. Попередніх повідомлень на цьому пристрої немає; нові з’являтимуться тут. |
| No messages here yet | Тут ще немає повідомлень |
| Scroll to newest messages | До найновіших повідомлень |
| Loading newer messages… | Завантаження новіших повідомлень… |

## Messages the app closed on

| English | Ukrainian |
| --- | --- |
| The app closed before your messages to {chats} were scheduled. They are back in the message field. | Програма закрилася, перш ніж ваші повідомлення було заплановано. Чати: {chats}. Вони знову в полі повідомлення. |
| The app closed before your messages to {chats} were sent. They are back in the message field. | Програма закрилася, перш ніж ваші повідомлення було надіслано. Чати: {chats}. Вони знову в полі повідомлення. |
| The app closed as your messages to {chats} were being scheduled: look whether they went. They are back in the message field. | Програма закрилася, коли ваші повідомлення планувалися: перевірте, чи їх заплановано. Чати: {chats}. Вони знову в полі повідомлення. |
| The app closed as your messages to {chats} were being sent: look whether they went. They are back in the message field. | Програма закрилася, коли ваші повідомлення надсилалися: перевірте, чи їх надіслано. Чати: {chats}. Вони знову в полі повідомлення. |
| The app closed before your message to {chats} was scheduled. It is back in the message field. | Програма закрилася, перш ніж ваше повідомлення було заплановано. Чат: {chats}. Воно знову в полі повідомлення. |
| The app closed before your message to {chats} was sent. It is back in the message field. | Програма закрилася, перш ніж ваше повідомлення було надіслано. Чат: {chats}. Воно знову в полі повідомлення. |
| The app closed as your message to {chats} was being scheduled: look whether it went. It is back in the message field. | Програма закрилася, коли ваше повідомлення планувалося: перевірте, чи його заплановано. Чат: {chats}. Воно знову в полі повідомлення. |
| The app closed as your message to {chats} was being sent: look whether it went. It is back in the message field. | Програма закрилася, коли ваше повідомлення надсилалося: перевірте, чи його надіслано. Чат: {chats}. Воно знову в полі повідомлення. |

## Messenger: earlier messages from the backup

| English | Ukrainian |
| --- | --- |
| Earlier messages now load as you scroll up | Давніші повідомлення тепер завантажуються, коли ви гортаєте вгору |
| Finish restoring earlier messages | Завершити відновлення давніших повідомлень |
| Restore earlier messages | Відновити давніші повідомлення |
| 1 PIN attempt is left. | Лишилася 1 спроба ввести PIN-код. |
| {count} PIN attempts are left. Sending a PIN can use one, even when it is right. | Лишилася {count} спроба ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний. / Лишилося {count} спроби ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний. / Лишилося {count} спроб ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний. |
| Open the backup with | Чим відкрити резервну копію |
| 40 letters and digits | 40 літер і цифр |
| 6 digits | 6 цифр |
| Hide | Сховати |
| Show | Показати |
| The recovery code is the one Messenger gave you to save when secure storage was set up. Using it spends no PIN attempts. | Код відновлення — це той, який Messenger дав вам зберегти, коли налаштовували безпечне сховище. Він не витрачає спроб ввести PIN-код. |
| After too many wrong PINs, Messenger stops accepting the PIN for good. First check how many attempts are left; checking uses none. | Після надто багатьох неправильних PIN-кодів Messenger назавжди перестане їх приймати. Спершу перевірте, скільки спроб лишилося: перевірка їх не витрачає. |
| Adding this app to your backup was begun, but Messenger’s answer did not arrive. Finishing sends the same request once more; the PIN or code is not needed again. | Додавання цієї програми до резервної копії розпочато, але відповідь Messenger не надійшла. Завершення надішле той самий запит ще раз; PIN-код чи код відновлення більше не потрібні. |
| Messenger keeps an encrypted backup of your end-to-end encrypted chats. Restoring adds this app to that backup as one more device and changes nothing else in it. Facebook may log this account out here because of it. | Messenger зберігає зашифровану резервну копію ваших чатів із наскрізним шифруванням. Відновлення додає до неї цю програму як ще один пристрій і більше нічого в ній не змінює. Через це Facebook може завершити тут сеанс цього облікового запису. |
| Checking… | Перевірка… |
| Restoring… | Відновлення… |
| Check attempts | Перевірити спроби |
| Finish | Завершити |
| Restore | Відновити |

## Music library

| English | Ukrainian |
| --- | --- |
| Pause | Призупинити |
| Play | Відтворити |
| More for {song} | Більше про «{song}» |
| Newest | Найновіші |
| Title *(of a song)* | Назва |
| Artist | Виконавець |
| Repeat: off | Повтор: вимкнено |
| Repeat: all | Повтор: усе |
| Repeat: one song | Повтор: одна пісня |
| Playlists | Списки відтворення |
| All songs | Усі пісні |
| New playlist | Новий список відтворення |
| Playlist | Список відтворення |
| Add from device | Додати з пристрою |
| Add a folder | Додати папку |
| Add a link | Додати посилання |
| Play all | Відтворити все |
| Shuffle | Перемішати |
| Up next | Далі в черзі |
| Delete playlist | Видалити список відтворення |
| Sort by | Сортувати за |
| Opening your library… | Відкриття бібліотеки… |
| No songs in this playlist yet | У цьому списку ще немає пісень |
| No music yet. Add songs from this device, a link, or a message’s menu. | Музики ще немає. Додайте пісні з цього пристрою, за посиланням або через меню повідомлення. |
| Send music | Надіслати музику |
| Adding… | Додавання… |
| Close music | Закрити музику |
| Search music | Пошук музики |
| Choose from device | Вибрати на пристрої |
| Songs | Пісні |
| {count} songs · {size} on this device | {count} пісня · {size} на цьому пристрої / {count} пісні · {size} на цьому пристрої / {count} пісень · {size} на цьому пристрої |
| Close this | Закрити це |
| Song menu | Меню пісні |
| Play next | Відтворити наступною |
| Open in its app | Відкрити в її програмі |
| Open in {app} | Відкрити в {app} |
| Send to chat | Надіслати в чат |
| Rename | Перейменувати |
| A link: its music is not kept here | Посилання: сама музика тут не зберігається |
| Playlists with “{song}” | Списки відтворення з «{song}» |
| Send to | Кому надіслати |
| Send “{song}” to… | Кому надіслати «{song}» |
| Search chats | Пошук чатів |
| Send to {chat} | Надіслати: {chat} |
| Nothing is playing | Нічого не відтворюється |
| Link to a song | Посилання на пісню |
| YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal or Bandcamp. The link is kept, not its music. | YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal або Bandcamp. Зберігається посилання, а не сама музика. |
| Playlist name | Назва списку відтворення |
| Delete this playlist? | Видалити цей список відтворення? |
| Its songs stay in your library. | Його пісні лишаться у вашій бібліотеці. |
| Title and artist | Назва й виконавець |
| Remove song | Прибрати пісню |
| Remove “{song}”? | Прибрати «{song}»? |
| The link goes from your library. | Посилання зникне з вашої бібліотеки. |
| The song goes from this device. Messages keep theirs. | Пісня зникне з цього пристрою. У повідомленнях вона лишиться. |

## Music library: links

| English | Ukrainian |
| --- | --- |
| The song could not be read | Не вдалося прочитати пісню |

## Music library: notices

| English | Ukrainian |
| --- | --- |
| This is not a music file | Це не музичний файл |
| There is no space left for more songs | Немає місця для нових пісень |
| Could not add to the library: {error} | Не вдалося додати до бібліотеки: {error} |
| These songs are in your library already | Ці пісні вже є у вашій бібліотеці |
| This is in your library already | Це вже є у вашій бібліотеці |
| Added to your library: {song} | Додано до вашої бібліотеки: {song} |
| Added {count} songs to your library | До вашої бібліотеки додано {count} пісню / До вашої бібліотеки додано {count} пісні / До вашої бібліотеки додано {count} пісень |
| {added}; {failed} could not be added | {added}; не вдалося додати: {failed} |
| Music library: {error} | Музична бібліотека: {error} |
| This is not a link | Це не посилання |
| Links to YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal and Bandcamp can be added | Можна додавати посилання на YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal і Bandcamp |
| Adding to your library… | Додавання до бібліотеки… |
| Plays next: {song} | Гратиме наступною: {song} |
| Could not play: {error} | Не вдалося відтворити: {error} |

## Music library: the stored songs

| English | Ukrainian |
| --- | --- |
| The song is no longer in the library | Пісні вже немає в бібліотеці |

## My bio

| English | Ukrainian |
| --- | --- |
| Bio of {panel} | Про себе: {panel} |
| Close bio | Закрити «Про себе» |
| A few words about you | Кілька слів про себе |
| Too long by {value} | Задовго на {value} |

## My photos

| English | Ukrainian |
| --- | --- |
| The network does not say who this account is. | Мережа не повідомляє, чий це обліковий запис. |
| Current photo | Поточне фото |
| Photo {number} | Фото {number} |
| Current | Поточне |
| Set photo {number} | Установити фото {number} |
| Set photo | Установити фото |
| Delete current photo | Видалити поточне фото |
| Delete photo {number} | Видалити фото {number} |
| Your photos | Ваші фото |
| Photos of {panel} | Фото: {panel} |
| Add photo | Додати фото |
| Close photos | Закрити фото |
| No photo | Немає фото |

## Notices of what failed

| English | Ukrainian |
| --- | --- |
| The original message is not available | Початкове повідомлення недоступне |
| Could not delete the chat: {error} | Не вдалося видалити чат: {error} |
| Could not change auto-delete: {error} | Не вдалося змінити автовидалення: {error} |
| Could not log out: {error} | Не вдалося вийти: {error} |
| Could not turn notifications on: {error} | Не вдалося ввімкнути сповіщення: {error} |

## Notifications in the browser

| English | Ukrainian |
| --- | --- |
| The notification worker did not start. | Службу сповіщень не запущено. |
| This browser cannot show notifications. | Цей браузер не може показувати сповіщення. |
| Notifications are blocked for this site. Allow them in the browser’s site settings. | Сповіщення для цього сайту заблоковано. Дозвольте їх у налаштуваннях сайту в браузері. |

## Notifications of the page

| English | Ukrainian |
| --- | --- |
| New message | Нове повідомлення |

## People on networks, friend requests, new group

| English | Ukrainian |
| --- | --- |
| Where to search | Де шукати |
| All networks | Усі мережі |
| People on the networks | Люди в мережах |
| People on {account} | Люди через {account} |
| The search failed | Пошук не вдався |
| Nobody found | Нікого не знайдено |
| Name, username or number | Ім’я, ім’я користувача або номер |
| Search on networks for “{query}” | Шукати «{query}» у мережах |
| Friend requests | Запити в друзі |
| {name} will not be able to write to you on {network}. | {name} не зможе писати вам у {network}. |
| You and {name} will no longer be connected on {network}. | Ви й {name} більше не будете пов’язані в {network}. |
| this person | ця людина |
| Delete the request? | Видалити запит? |
| The message from {name} goes from {network}, and they are not told. | Повідомлення від {name} зникне з {network}, і людина про це не дізнається. |
| Group name | Назва групи |
| Add members | Додати учасників |
| No private chats on this account yet | У цьому обліковому записі ще немає приватних чатів |
| You write to most | Найчастіше пишете |
| Creating… | Створення… |

## Photos, videos, voice and files in a chat

| English | Ukrainian |
| --- | --- |
| Preparing | Підготовка |
| Loading | Завантаження |
| Uploading | Вивантаження |
| Downloading | Завантаження |
| 🔥 Deleted in Telegram · kept here | 🔥 Видалено в Telegram · збережено тут |
| 🔥 View once · kept here | 🔥 Один перегляд · збережено тут |
| 🔥 {seconds}s | 🔥 {seconds} с |
| 🔥 Destroying… | 🔥 Знищення… |
| 🔥 Timer running | 🔥 Таймер працює |
| Opens it in Telegram, which starts its self-destruct timer | Відкриває це в Telegram, і там запускається таймер самознищення |
| 🔥 Open · {seconds}s timer | 🔥 Відкрити · таймер {seconds} с |
| 🔥 Open · view once | 🔥 Відкрити · один перегляд |
| This picture cannot be shown here. Tap to save it | Цей знімок не можна показати тут. Торкніться, щоб зберегти його |
| Tap to load again | Торкніться, щоб завантажити знову |
| Play video | Відтворити відео |
| Open GIF | Відкрити GIF |
| Open photo | Відкрити фото |
| Sending | Надсилання |
| GIF | GIF |
| Pause video message | Призупинити відеоповідомлення |
| Play video message | Відтворити відеоповідомлення |
| Video message controls | Керування відеоповідомленням |
| Seek | Перемотати |
| Sticker {sticker}: open its pack | Стікер {sticker}: відкрити його набір |
| Not played yet | Ще не прослухано |
| Pause voice message | Призупинити голосове повідомлення |
| Pause audio | Призупинити аудіо |
| Play voice message | Відтворити голосове повідомлення |
| Play audio | Відтворити аудіо |
| Voice message position | Позиція в голосовому повідомленні |
| Audio position | Позиція в аудіо |
| Getting it ready to play… {percent}% | Готуємо до відтворення… {percent}% |
| This file doesn't play here. | Цей файл тут не відтворюється. |
| Open in another app | Відкрити в іншому застосунку |
| Download {file} | Завантажити {file} |
| Save {file} | Зберегти {file} |
| FILE | ФАЙЛ |
| Preparing… | Підготовка… |
| Download failed · tap to retry | Не вдалося завантажити · торкніться, щоб повторити |
| {size} · tap to save | {size} · торкніться, щоб зберегти |
| Open {file} | Відкрити {file} |
| Media viewer | Перегляд медіа |
| Close viewer | Закрити перегляд |
| {number} of {count} | {number} з {count} |
| Show in chat | Показати в чаті |
| Previous | Попереднє |
| Next *(picture)* | Наступне |

## Pinned messages

| English | Ukrainian |
| --- | --- |
| Pinned message | Закріплене повідомлення |
| Pinned message #{number} | Закріплене повідомлення № {number} |
| Earlier pinned message | Раніше закріплене повідомлення |
| All pinned messages | Усі закріплені повідомлення |
| Pin this message? | Закріпити це повідомлення? |
| Notify everyone here | Сповістити всіх тут |
| Unpin all messages? | Відкріпити всі повідомлення? |
| They stay in the chat, for everyone. | Вони лишаться в чаті для всіх. |
| Unpin all | Відкріпити всі |
| Pinned messages | Закріплені повідомлення |

## Player

| English | Ukrainian |
| --- | --- |
| Player | Програвач |
| Previous track | Попередній запис |
| Next track | Наступний запис |
| Go to {title} | Перейти: {title} |
| Playback speed {rate}× | Швидкість відтворення {rate}× |
| Close player | Закрити програвач |
| {at} of {length} | {at} з {length} |

## Polls

| English | Ukrainian |
| --- | --- |
| your vote | ваш голос |
| correct answer | правильна відповідь |
| wrong answer | неправильна відповідь |
| + Add an option | + Додати варіант |
| Your option, then Enter | Ваш варіант, а тоді Enter |
| New option | Новий варіант |
| Poll: {question} | Опитування: {question} |
| Options | Варіанти |
| Results | Результати |
| Added by {name} | Додано: {name} |
| Who voted for {option} | Хто голосував за «{option}» |
| Explanation | Пояснення |
| Vote | Проголосувати |
| You can vote once it is sent | Голосувати можна буде, коли його буде надіслано |
| {voters} · Results after the poll closes | {voters} · Результати з’являться після закриття опитування |
| Anonymous voting | Анонімне голосування |
| Multiple answers | Кілька відповідей |
| Quiz mode | Режим вікторини |
| Others may add options | Інші можуть додавати варіанти |
| Remove: {what} | Прибрати: {what} |
| New quiz | Нова вікторина |
| New poll | Нове опитування |
| Ask a question | Поставте запитання |
| Question | Запитання |
| More about it (optional) | Докладніше (необов’язково) |
| About the poll | Про опитування |
| Picture for the poll | Зображення для опитування |
| Correct answer: option {number} | Правильна відповідь: варіант {number} |
| Add an option | Додати варіант |
| Option {number} | Варіант {number} |
| Picture for option {number} | Зображення для варіанта {number} |
| Remove option {number} | Прибрати варіант {number} |
| You have added the most options. | Ви додали найбільшу кількість варіантів. |
| You can add {count} more options. | Можна додати ще {count} варіант. / Можна додати ще {count} варіанти. / Можна додати ще {count} варіантів. / Можна додати ще {count} варіанта. |
| Ends after | Завершиться через |
| Tap the circle by the correct answer. | Торкніться кружечка біля правильної відповіді. |
| Explanation (optional) | Пояснення (необов’язково) |
| If you stop this poll now, nobody will be able to vote in it anymore. This cannot be undone. | Якщо зупинити опитування зараз, у ньому більше ніхто не зможе проголосувати. Скасувати це не можна. |

## Polls: lines and what is wrong

| English | Ukrainian |
| --- | --- |
| No end | Без завершення |
| Final results | Остаточні результати |
| Anonymous quiz | Анонімна вікторина |
| Quiz | Вікторина |
| Anonymous poll | Анонімне опитування |
| Public poll | Відкрите опитування |
| No answers | Немає відповідей |
| No votes | Немає голосів |
| {count} answers | {count} відповідь / {count} відповіді / {count} відповідей |
| {count} votes | {count} голос / {count} голоси / {count} голосів / {count} голосу |
| Enter a question | Введіть запитання |
| The question is longer than {count} characters | Запитання довше за дозволене: щонайбільше {count} символів |
| Add at least two options | Додайте щонайменше два варіанти |
| An option is longer than {count} characters | Варіант довший за дозволений: щонайбільше {count} символів |
| Two options are the same | Два варіанти однакові |
| Choose the correct answer | Виберіть правильну відповідь |
| The explanation is longer than {count} characters | Пояснення довше за дозволене: щонайбільше {count} символів |

## Profile

| English | Ukrainian |
| --- | --- |
| No saved messages from other chats | Немає збережених повідомлень з інших чатів |
| No messages saved from here | Звідси нічого не збережено |
| No music here yet | Тут ще немає музики |
| No voice messages here yet | Тут ще немає голосових повідомлень |
| No GIFs here yet | Тут ще немає GIF |
| Video {duration} | Відео {duration} |
| Saved from {topic} | Збережено з «{topic}» |
| Link {link} | Посилання {link} |
| Video message · {duration} | Відеоповідомлення · {duration} |
| Saved from | Збережено з |
| Profile photos | Фото профілю |
| Change photo | Змінити фото |
| Open chat | Відкрити чат |
| Phone | Телефон |
| Show all saved messages | Показати всі збережені повідомлення |
| Shared media | Спільні медіа |

## Profile: the bio

| English | Ukrainian |
| --- | --- |
| Description | Опис |

## Proxies

| English | Ukrainian |
| --- | --- |
| Enter the address of the proxy. | Введіть адресу проксі. |
| The address must be numbers, such as 192.0.2.1. Look the name up first. | Адреса має складатися з чисел, наприклад 192.0.2.1. Спершу дізнайтеся адресу за назвою. |
| The port is a number from 1 to 65535. | Порт — це число від 1 до 65535. |
| Enter the secret of the proxy. | Введіть секрет проксі. |
| It works: the answer took {count} ms. | Працює: відповідь надійшла за {count} мс. |
| The address was found. | Адресу знайдено. |
| {network}'s own | Власний, {network} |
| Look up the name? | Дізнатися адресу за назвою? |
| Your DNS server will learn that you look for {server}. | Ваш DNS-сервер дізнається, що ви шукаєте {server}. |
| Look up | Дізнатися |
| Look up its address | Дізнатися адресу |
| Port | Порт |
| Secret | Секрет |
| User name | Ім’я користувача |
| Save and use | Зберегти й використовувати |
| Go without a proxy? | Вимкнути проксі? |
| Without a proxy {network} sees your own address, and your provider sees that you use {network}. | Без проксі {network} бачить вашу справжню адресу, а ваш провайдер бачить, що ви користуєтеся {network}. |
| Go without | Вимкнути проксі |
| Proxies | Проксі |
| No proxy | Без проксі |
| Try *(a proxy)* | Перевірити |
| Try {proxy} | Перевірити {proxy} |
| Remove {proxy} | Прибрати {proxy} |
| Add a proxy | Додати проксі |
| Proxy for {network} | Проксі для {network} |
| Close proxies | Закрити список проксі |
| For all your {network} accounts, and for {network} only: other networks, maps, links and a phone's push service go without it. While the proxy does not answer, {network} stays offline. That was checked on Linux, connection by connection, and not yet on a phone. | Для всіх ваших облікових записів {network} і лише для {network}: інші мережі, карти, посилання та служба push-сповіщень телефона працюють без нього. Поки проксі не відповідає, {network} лишається офлайн. Це перевірено на Linux, з’єднання за з’єднанням, але ще не на телефоні. |

## Reactions

| English | Ukrainian |
| --- | --- |
| Could not read the list | Не вдалося прочитати список |
| All {total} | Усі {total} |
| All reactions | Усі реакції |
| {emoji} reactions | Реакції {emoji} |
| Who reacted | Хто відреагував |
| Double tap reaction | Реакція на подвійне натискання |
| A double tap on a message adds it. Kept with {account}. | Подвійне натискання на повідомлення додає її. Зберігається в обліковому записі {account}. |
| A double tap on a message adds it. Kept on this device. | Подвійне натискання на повідомлення додає її. Зберігається на цьому пристрої. |

## Reading a page in the app

| English | Ukrainian |
| --- | --- |
| This page cannot be shown in the app | Цю сторінку не можна показати в програмі |
| Audio | Аудіо |
| View picture | Переглянути зображення |
| Show less | Згорнути |
| Show all | Показати все |
| Show on the map | Показати на карті |
| This part does not show in this app | Цю частину програма не показує |
| Post: {post} | Допис: {post} |
| Read the post | Читати допис |
| ⚡ Read here | ⚡ Читати тут |
| Article | Стаття |
| Open the site | Відкрити сайт |
| Close article | Закрити статтю |
| Loading… | Завантаження… |

## Recording a video message

| English | Ukrainian |
| --- | --- |
| Allow the camera and microphone to record a video message. | Щоб записати відеоповідомлення, дозвольте доступ до камери та мікрофона. |
| No camera to record a video message with. | Немає камери, щоб записати відеоповідомлення. |
| Could not record a video message here. | Тут не вдалося записати відеоповідомлення. |
| The camera stopped. | Камера зупинилася. |

## Recording voice

| English | Ukrainian |
| --- | --- |
| Could not finish the recording. | Не вдалося завершити запис. |
| Allow the microphone to record a voice message. | Щоб записати голосове повідомлення, дозвольте доступ до мікрофона. |
| No microphone to record with. | Немає мікрофона для запису. |

## Reminders, snoozing, sending later

| English | Ukrainian |
| --- | --- |
| In 1 hour | Через годину |
| This evening | Сьогодні ввечері |
| Tomorrow morning | Завтра вранці |
| Next week | Наступного тижня |
| {title} is muted until {at} | «{title}» без звуку; звук повернеться {at} |
| Goes {at}, if the app is running then | Буде надіслано {at}, якщо програма тоді працюватиме |
| Reminder set for {at} | Нагадування встановлено: {at} |
| {title} is snoozed until a new message | «{title}» відкладено до нового повідомлення |
| {title} is snoozed until {at}, or a new message | «{title}» відкладено; повернеться {at} або з новим повідомленням |
| {chat} is not in your chats now | Зараз серед ваших чатів немає «{chat}» |
| {title} is back in your chats | «{title}» знову серед ваших чатів |
| Snooze chat | Відкласти чат |
| Send later | Надіслати пізніше |
| Mute until | Вимкнути звук до |
| Remind me | Нагадати |
| {title} leaves the chat list until then, or until a new message. | «{title}» зникне зі списку чатів до того часу або до нового повідомлення. |
| {network} cannot schedule this, so the app sends it itself: it has to be running and connected at that time. | {network} не вміє цього планувати, тож програма надішле це сама: тоді вона має працювати й бути на зв’язку. |
| {title} is silent until then. | До того часу «{title}» мовчить. |
| About {chat}. Kept on this device only. | Про чат «{chat}». Зберігається лише на цьому пристрої. |
| About a message in {chat}. Kept on this device only. | Про повідомлення в чаті «{chat}». Зберігається лише на цьому пристрої. |
| Until a new message | До нового повідомлення |
| Date | Дата |
| Time | Час |
| Snooze | Відкласти |
| Send then | Надіслати тоді |
| Mute | Вимкнути звук |
| Set reminder | Установити нагадування |
| A message was not sent | Повідомлення не надіслано |
| {count} messages were not sent | Не надіслано {count} повідомлення / Не надіслано {count} повідомлень |
| Reminder due | Настав час нагадування |
| {count} reminders due | {count} нагадування на часі / {count} нагадувань на часі |
| Reminders due | Настав час нагадувань |
| Reminders and snoozed chats | Нагадування й відкладені чати |
| Reminders | Нагадування |
| None. Choose Remind me in the menu of a message or a chat. | Немає. Виберіть «Нагадати» в меню повідомлення або чату. |
| Due {when} | Настав час: {when} |
| Done | Готово |
| Cancel reminder | Скасувати нагадування |
| Messages to send | Повідомлення до надсилання |
| To send: {chat} | Надіслати: {chat} |
| Being sent | Надсилається |
| {when}, if the app is running | {when}, якщо програма працюватиме |
| Send now | Надіслати зараз |
| Snoozed chats | Відкладені чати |
| None. Choose Snooze in the menu of a chat. | Немає. Виберіть «Відкласти» в меню чату. |
| Snoozed: {chat} | Відкладено: {chat} |
| Until {at}, or a new message | Повернеться {at} або з новим повідомленням |
| Unsnooze | Не відкладати |
| Shows new messages, but not those of muted and snoozed chats or of the chat you are reading. | Показує нові повідомлення, крім тих, що в чатах без звуку, у відкладених чатах і в чаті, який ви читаєте. |
| Notifications | Сповіщення |
| This computer | Цей комп’ютер |
| Closing the window hides it; the tray icon opens it again, or quits. | Закриття вікна лише ховає його; значок у лотку відкриває його знову або завершує програму. |
| This desktop shows no tray icons, so closing the window quits. | Ця стільниця не показує значків у лотку, тож закриття вікна завершує програму. |
| Keep running when closed | Працювати після закриття |
| Open at login | Відкривати під час входу |

## Replying in another chat, quoting

| English | Ukrainian |
| --- | --- |
| Choose the part of the message to answer. With nothing chosen, the whole message is answered. | Виберіть частину повідомлення, на яку відповідаєте. Якщо нічого не вибрати, це буде відповідь на все повідомлення. |
| Message to quote from | Повідомлення для цитування |
| Reply in another chat | Відповісти в іншому чаті |
| Search chats to reply in | Пошук чатів для відповіді |
| Reply in {chat} | Відповісти в чаті: {chat} |
| Quote a part | Цитувати частину |

## Reporting spam

| English | Ukrainian |
| --- | --- |
| Report spam | Поскаржитися на спам |
| Block and report | Заблокувати й поскаржитися |
| The group goes to “Spam” in the account’s settings. You stay in it. | Група потрапить до «Спаму» в налаштуваннях облікового запису. Ви лишитеся в ній. |
| They cannot write to you any more. The chat goes to “Spam” in the account’s settings. | Вам більше не зможуть писати. Чат потрапить до «Спаму» в налаштуваннях облікового запису. |
| Its latest messages go to {network} for review, and may go to your carrier, which may charge for that. A report cannot be taken back. | Останні повідомлення буде надіслано до {network} на перевірку, а можливо, і вашому оператору, який може стягнути за це плату. Скаргу не можна відкликати. |
| Its latest messages go to {network} for review. A report cannot be taken back. | Останні повідомлення буде надіслано до {network} на перевірку. Скаргу не можна відкликати. |
| Report {name}? | Поскаржитися: {name}? |
| Block and report {name}? | Заблокувати й поскаржитися: {name}? |

## Saving a chat to files

| English | Ukrainian |
| --- | --- |
| The files could not be written to that folder. | Не вдалося записати файли до цієї папки. |
| {count} files | {count} файл / {count} файли / {count} файлів / {count} файлу |
| All messages of “{title}” go to a new folder in the one you pick. No other chat is saved. | Усі повідомлення чату «{title}» буде збережено в новій папці всередині тієї, яку ви виберете. Інші чати не зберігаються. |
| With photos, videos and files | З фото, відео та файлами |
| The files are not encrypted: anyone who opens the folder can read them. A long chat takes a while, as it is loaded page by page. Self-destructing media you did not open is left out. | Файли не зашифровано: їх може прочитати кожен, хто відкриє папку. Довгий чат зберігається не одразу, бо завантажується частинами. Самознищувані медіа, яких ви не відкривали, не зберігаються. |
| Choose a folder | Вибрати папку |
| Saving: {what}… | Збереження: {what}… |
| Stop | Зупинити |
| Saved {what} to the folder you picked. | Збережено у вибраній папці: {what}. |
| Saved {what} to {folder}. | Збережено в {folder}: {what}. |
| {count} files could not be loaded; the messages say which. | Не вдалося завантажити {count} файл; у повідомленнях зазначено, який саме. / Не вдалося завантажити {count} файли; у повідомленнях зазначено, які саме. / Не вдалося завантажити {count} файлів; у повідомленнях зазначено, які саме. / Не вдалося завантажити {count} файлу; у повідомленнях зазначено, які саме. |
| Save chat to files | Зберегти чат у файли |
| Stop saving | Зупинити збереження |
| Close saving | Закрити збереження |

## Scheduled messages

| English | Ukrainian |
| --- | --- |
| Message scheduled {at} | Повідомлення заплановано: {at} |
| The message will be sent when the user is online | Повідомлення буде надіслано, коли користувач з’явиться онлайн |
| Could not schedule a message: {error}. | Не вдалося запланувати повідомлення: {error}. |
| Send options | Параметри надсилання |
| Send with an effect | Надіслати з ефектом |
| Send with effect {emoji} | Надіслати з ефектом {emoji} |
| Send without sound | Надіслати без звуку |
| Schedule message | Запланувати повідомлення |
| Send when online | Надіслати, коли з’явиться онлайн |
| Reschedule message | Перенести повідомлення |
| Reschedule | Перенести |
| Scheduled messages | Заплановані повідомлення |
| Loading scheduled messages… | Завантаження запланованих повідомлень… |
| Could not load scheduled messages | Не вдалося завантажити заплановані повідомлення |
| No scheduled messages here yet | Тут ще немає запланованих повідомлень |
| Scheduled message: {text} | Заплановане повідомлення: {text} |
| Scheduling… | Планування… |

## Search by member

| English | Ukrainian |
| --- | --- |
| from: | від: |
| Clear from: {sender} | Прибрати відбір за відправником: {sender} |
| Search by member | Пошук за учасником |
| No members found | Учасників не знайдено |
| Loading members… | Завантаження учасників… |

## Secret chats and encryption

| English | Ukrainian |
| --- | --- |
| The network did not say yet who this is. Try again. | Мережа ще не повідомила, хто це. Спробуйте ще раз. |
| The key as a picture | Ключ як зображення |
| Waiting for the other person to come online: nothing can be sent before that, and there is no key yet. | Очікування, поки інша людина з’явиться онлайн: до того нічого не можна надіслати, і ключа ще немає. |
| This chat was ended: nothing more can be sent in it. | Цей чат завершено: у ньому більше нічого не можна надіслати. |
| The key as text | Ключ як текст |
| Compare this with what the other person sees, face to face or in a call. When both are the same, nobody can read along. | Порівняйте це з тим, що бачить інша людина, під час зустрічі або дзвінка. Якщо все збігається, ніхто сторонній не може вас читати. |
| End the secret chat? | Завершити секретний чат? |
| It ends for both of you and cannot be started again. A new one has a new key. | Він завершиться для вас обох, і відновити його не можна. У нового буде новий ключ. |
| End it | Завершити |
| End secret chat | Завершити секретний чат |
| Encryption | Шифрування |
| Close encryption | Закрити шифрування |
| This chat with {name} is not encrypted end to end: the network can read it. | Цей чат ({name}) не має наскрізного шифрування: мережа може його читати. |
| A secret chat can be read only on this device and on theirs, and stays on this device: your other devices do not show it. | Секретний чат можна читати лише на цьому пристрої та на пристрої співрозмовника. Він лишається тут: інші ваші пристрої його не показують. |
| Start secret chat | Почати секретний чат |

## Sending a contact

| English | Ukrainian |
| --- | --- |
| {contact} is not on {network} | {contact}: немає в {network} |
| Contact: {name} | Контакт: {name} |
| Copy | Копіювати |
| Send contact | Надіслати контакт |
| From the phone… | З телефона… |
| Loading contacts… | Завантаження контактів… |
| No contacts here. | Тут немає контактів. |
| No contact found. | Контакт не знайдено. |
| Send {contact}? | Надіслати контакт «{contact}»? |

## Settings: appearance

| English | Ukrainian |
| --- | --- |
| Is this how it should look? | Отак має бути? |
| Just like this | Саме так |
| Text size | Розмір тексту |
| Style | Стиль |
| Night mode | Нічний режим |
| By hand | Вручну |
| As this device has it | Як на цьому пристрої |
| At night | Уночі |
| From | Від |
| Until | До |
| Colours | Кольори |
| Usual *(colours)* | Звичайні |
| Background | Тло |
| Only on this device; nobody else sees it. | Лише на цьому пристрої; більше ніхто цього не бачить. |
| Plain | Без малюнка |
| My picture | Моє зображення |
| Background picture | Зображення тла |

## Settings: keyboard shortcuts

| English | Ukrainian |
| --- | --- |
| Stop waiting for keys: {title} | Не чекати на клавіші: {title} |
| Press keys… | Натисніть клавіші… |
| Use the shortcut: {title} | Використовувати комбінацію: {title} |
| Change {keys}: {title} | Змінити {keys}: {title} |
| Add keys: {title} | Додати клавіші: {title} |
| Set keys | Задати клавіші |
| Clear: {title} | Прибрати клавіші: {title} |
| Put back the usual keys: {title} | Повернути звичайні клавіші: {title} |
| Reset | Скинути |
| {keys} is also for “{title}” | {keys} — також для «{title}» |
| Click keys and press new ones. While the page waits, Esc leaves them as they are. | Клацніть клавіші й натисніть нові. Поки сторінка чекає, Esc лишає їх як є. |
| Put back all the usual keys | Повернути всі звичайні клавіші |

## Settings: the accounts and the page of each

| English | Ukrainian |
| --- | --- |
| Connected | З’єднано |
| Logged out | Вихід виконано |
| Waiting for network… | Очікування мережі… |
| Added twice | Додано двічі |
| Its chats are in the list once already. Removing it here leaves the other login as it is. | Його чати вже є в списку. Якщо прибрати його тут, інший вхід лишиться без змін. |
| Log in again | Увійти знову |
| {named}, {network}, added twice | {named}, {network}, додано двічі |
| Settings of {named} | Налаштування: {named} |
| Add account | Додати обліковий запис |
| On *(switch)* | Увімкнено |
| Off *(switch)* | Вимкнено |
| Profile | Профіль |
| Photos | Фото |
| Photos of {named} | Фото: {named} |
| Bio | Про себе |
| Bio of {named} | Про себе: {named} |
| Status | Статус |
| Status of {named} | Статус: {named} |
| Privacy and security | Приватність і безпека |
| Chats | Чати |
| Folders | Папки |
| Folders of {named} | Папки: {named} |
| Quick replies | Швидкі відповіді |
| Quick replies of {named} | Швидкі відповіді: {named} |
| This device | Цей пристрій |
| Remove | Прибрати |
| Log out | Вийти |
| Remove {named} | Прибрати: {named} |
| Log out of {named} | Вийти: {named} |
| Saved messages of | Збережені повідомлення: чиї? |
| Starred messages of | Повідомлення із зіркою: чиї? |
| Open with | Відкрити через |
| Cancel | Скасувати |

## Settings: the language

| English | Ukrainian |
| --- | --- |
| This language could not be loaded. | Не вдалося завантажити цю мову. |
| Language | Мова |
| A machine made this translation; nobody who speaks the language has read it yet. | Цей переклад зробила машина; ніхто, хто володіє мовою, його ще не читав. |

## Settings: the list, privacy, notifications, data

| English | Ukrainian |
| --- | --- |
| Privacy and lock | Приватність і блокування |
| Appearance | Вигляд |
| Data and downloads | Дані й завантаження |
| Shortcuts | Клавіші |
| Transcription | Мовлення |
| No read receipts, typing or online status while you read. Sending a message still shows you online, as Telegram requires. | Поки ви читаєте, інші не бачать прочитання, набору тексту й статусу «онлайн». Надсилання повідомлення все одно показує вас онлайн, як вимагає Telegram. |
| Hides the app from screenshots and screen capture where the device allows it (the Android app). | Приховує програму зі знімків і записів екрана там, де це дозволяє пристрій (програма для Android). |
| Streamer mode | Режим стримера |
| Through Google's push service (FCM), as the official apps get them, for the networks that send it; the others keep using UnifiedPush (Sunup). | Через службу push-сповіщень Google (FCM), як їх отримують офіційні програми, для мереж, які ними користуються; решта й далі працює через UnifiedPush (Sunup). |
| Native notifications | Системні сповіщення |
| WhatsApp sends this app no pushes, so the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet. Off, it looks about every 15 minutes. | WhatsApp не надсилає цій програмі push-сповіщень, тож вона сама лишається на зв’язку, коли закрита, і показує нові повідомлення. Скільки це забирає заряду, ще не виміряно. Якщо вимкнути, вона перевірятиме приблизно кожні 15 хвилин. |
| Stay connected to WhatsApp | Лишатися на зв’язку з WhatsApp |
| Messenger sends this app no notifications for encrypted chats, and most of its chats are. While this is off and the app is closed, you hear of a message there only when you open the app. On, the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet. | Messenger не надсилає цій програмі сповіщень про зашифровані чати, а таких у ньому більшість. Поки це вимкнено й програму закрито, про повідомлення в них ви дізнаєтеся, лише коли відкриєте програму. Якщо ввімкнути, вона сама лишатиметься на зв’язку, коли закрита, і показуватиме нові повідомлення. Скільки це забирає заряду, ще не виміряно. |
| Stay connected to Messenger | Лишатися на зв’язку з Messenger |
| Shows new messages while this site is closed. The browser asks for permission first. | Показує нові повідомлення, поки цей сайт закрито. Спершу браузер попросить дозволу. |
| Background download | Завантаження у фоні |
| Keeps every chat's messages on this device, a chat at a time and slowly. Nothing is marked as read. | Зберігає повідомлення всіх чатів на цьому пристрої, повільно й по одному чату. Нічого не позначається прочитаним. |
| Download all chats in the background | Завантажувати всі чати у фоні |
| Storage of {account} | Сховище: {account} |
| Hide chats nobody wrote in | Ховати чати, де ніхто не писав |
| Put people I never answered aside | Відкладати тих, кому я не відповідаю |
| Shared posts and stories don’t notify | Без сповіщень про поширені дописи й історії |
| Stories above the chat list | Історії над списком чатів |
| Chats in the share menu | Чати в меню «Поділитися» |
| Auto-Detect | Автовизначення |
| Languages | Мови |
| No setting has this name. | Налаштування з такою назвою немає. |
| Settings found | Знайдені налаштування |
| Close settings | Закрити налаштування |
| Search settings | Пошук налаштувань |
| Are you sure? | Ви впевнені? |

## Settings: what loads by itself

| English | Ukrainian |
| --- | --- |
| Always | Завжди |
| Not on mobile data | Не через мобільний інтернет |
| Never | Ніколи |
| Loading by itself | Автоматичне завантаження |
| Everything else loads when you tap it. | Решта завантажується, коли ви її торкнетеся. |
| GIFs | GIF |

## Sharing into the app

| English | Ukrainian |
| --- | --- |
| This home screen takes no icons from apps | Цей головний екран не приймає значків від програм |
| Sending to {chats} | Надсилання: {chats} |
| Not sent to {chats}: such files are not taken there | Не надіслано: {chats}. Там не приймають таких файлів |
| Send its picture too | Надіслати і зображення |
| Only the first {files} are taken; {over} more were shared. | Узято лише перші {files}; ще {over} не ввійшло. |
| Send what was shared to | Кому надіслати те, чим поділилися |
| Send a contact to… | Надіслати контакт… |
| Send {files} to… | Надіслати {files}… |
| Search chats to send to | Пошук чатів для надсилання |
| Send to {chats} | Надіслати: {chats} |
| Add to home screen | Додати на головний екран |

## Sharing text with another app

| English | Ukrainian |
| --- | --- |
| It could not be shared | Не вдалося поділитися |

## Sounds of a chat, notes, events, communities

| English | Ukrainian |
| --- | --- |
| All messages | Усі повідомлення |
| Only mentions of me | Лише згадки про мене |
| Nothing | Нічого |
| Online | У мережі |
| Away | Немає на місці |
| Do not disturb | Не турбувати |
| The network tells you of nothing. | Мережа ні про що вас не сповіщає. |
| Hidden | Невидимий режим |
| You are shown as offline. | Інші бачать, що ви не в мережі. |
| Mentions | Згадки |
| Nobody has mentioned you lately | Останнім часом вас ніхто не згадував |
| Kept | Залишені |
| None. Choose Keep in the menu of a message. | Немає. Виберіть «Залишити» в меню повідомлення. |
| Show more | Показати ще |
| Tell me of | Сповіщати про |
| Account | Обліковий запис |
| You | Ви |
| Take off this list | Прибрати з цього списку |
| Saving… | Збереження… |
| Others see it beside your name for a day. | Інші бачать це біля вашого імені протягом доби. |
| Shown as | Як вас видно |
| Status text | Текст статусу |
| A few words, seen by others | Кілька слів, які бачать інші |
| Save | Зберегти |
| Only you see it, on all your devices. | Бачите лише ви, на всіх своїх пристроях. |
| Note | Нотатка |
| What to remember about them | Що варто пам’ятати про цю людину |
| Everyone there sees it. Empty: your usual name. | Це бачать усі там. Якщо порожньо — ваше звичайне ім’я. |
| Your name here | Ваше ім’я тут |
| Your usual name | Ваше звичайне ім’я |
| On now | Триває |
| {count} interested | Цікавляться: {count} |
| Not interested any more | Більше не цікаво |
| Interested | Цікаво |
| Name of the event | Назва події |
| Starts | Початок |
| Start date | Дата початку |
| Start time | Час початку |
| Ends (may be empty) | Кінець (необов’язково) |
| End date | Дата завершення |
| End time | Час завершення |
| Where (may be empty) | Де (необов’язково) |
| About the event | Про подію |
| About (may be empty) | Опис (необов’язково) |
| Create | Створити |
| New event | Нова подія |
| Nothing is planned | Нічого не заплановано |
| Events | Події |
| Announcements | Оголошення |
| {count} members | {count} учасник / {count} учасники / {count} учасників / {count} учасника |
| Open {chat} | Відкрити: {chat} |
| Join {chat} | Приєднатися: {chat} |
| Join | Об’єднати |
| Its groups stay, each on its own. The group for announcements goes away for everyone. This cannot be taken back. | Її групи лишаться, кожна сама по собі. Група для оголошень зникне для всіх. Скасувати це не можна. |
| End the community | Закрити спільноту |
| Name of the group | Назва групи |
| Name of the community | Назва спільноти |
| About the community | Про спільноту |
| This group is in no community | Ця група не належить до жодної спільноти |
| This group is in no community. Its admins can put it into one. | Ця група не належить до жодної спільноти. Її адміністратори можуть додати її до спільноти. |
| New community with this group | Нова спільнота з цією групою |
| Put into {community} | Додати до спільноти «{community}» |
| Groups of the community | Групи спільноти |
| New group | Нова група |
| Take this group out | Вилучити цю групу |
| New community | Нова спільнота |
| New group in the community | Нова група в спільноті |
| New post | Новий допис |
| No posts yet | Дописів ще немає |
| Posts | Дописи |
| Title | Заголовок |
| Name of the thread | Назва гілки |
| Text | Текст |
| First message (may be empty) | Перше повідомлення (необов’язково) |
| Post *(publish)* | Опублікувати |
| Start | Почати |
| Sounds | Звуки |
| Mentions and kept messages | Згадки й залишене |
| Status of {account} | Статус: {account} |
| Note on {name} | Нотатка: {name} |
| Your name in {chat} | Ваше ім’я в чаті «{chat}» |
| New thread | Нова гілка |
| Close | Закрити |
| Community | Спільнота |

## Sounds of a chat, notes, events, communities: notices

| English | Ukrainian |
| --- | --- |
| Topic | Тема |
| Kept. It is in Mentions and kept messages. | Залишено. Воно у «Згадках і залишеному». |

## Special messages: gifts, invites, checklists

| English | Ukrainian |
| --- | --- |
| {names} and {count} more | {names} та ще {count} |
| Story | Історія |
| Gift | Подарунок |
| Giveaway | Розіграш |
| Bill | Рахунок |
| Paid media | Платні медіа |
| Game | Гра |
| Event | Подія |
| Group invite | Запрошення до групи |
| Open link | Відкрити посилання |
| Go to the message | Перейти до повідомлення |
| View media | Переглянути медіа |
| Checklist: {title} | Список справ: {title} |
| {done} of {count} done | Виконано {done} з {count} |
| This account cannot tick these tasks | Цей обліковий запис не може позначати ці справи |
| Add a task | Додати справу |
| New task | Нова справа |
| Add | Додати |

## Starred messages

| English | Ukrainian |
| --- | --- |
| No message has a star yet. | Ще немає повідомлень із зіркою. |

## Stickers

| English | Ukrainian |
| --- | --- |
| Sticker saved | Стікер збережено |
| Remove sticker {sticker} | Прибрати стікер {sticker} |
| Sticker {sticker} | Стікер {sticker} |
| No stickers found | Стікерів не знайдено |
| Saved and recent | Збережені й нещодавні |
| No stickers yet. Save one from a chat, or tap a sticker to add its pack. | Стікерів ще немає. Збережіть стікер із чату або торкніться його, щоб додати набір. |
| No recent stickers | Нещодавніх стікерів немає |
| No saved stickers. A sticker’s menu in a chat has “Save sticker”. | Збережених стікерів немає. У меню стікера в чаті є «Зберегти стікер». |
| Remove… | Прибрати… |
| Search by emoji or name | Пошук за емодзі або назвою |
| Search stickers | Пошук стікерів |
| Sticker packs | Набори стікерів |
| Recent stickers | Нещодавні стікери |
| Saved stickers | Збережені стікери |
| Could not load stickers | Не вдалося завантажити стікери |

## Stories and posts

| English | Ukrainian |
| --- | --- |
| Story *(under the plus)* | Історія |
| Stories of {person} | Історії: {person} |
| Nobody saw it yet | Ще ніхто не бачив |
| Seen by {count}: {names} | Переглянули ({count}): {names} |
| Delete story | Видалити історію |
| Previous person | Попередня людина |
| Next person | Наступна людина |
| Close stories | Закрити історії |
| Could not load the stories | Не вдалося завантажити історії |
| Previous story | Попередня історія |
| Next story | Наступна історія |
| Reply… | Відповідь… |
| Reply to story | Відповісти на історію |
| Send reply | Надіслати відповідь |
| Could not load the posts | Не вдалося завантажити дописи |

## Stories: notices

| English | Ukrainian |
| --- | --- |
| The network does not say who this chat is with. | Мережа не повідомляє, з ким цей чат. |
| These stories are over. | Ці історії вже закінчилися. |
| Reply sent | Відповідь надіслано |
| The reaction was not sent | Реакцію не надіслано |
| The reaction was not sent: {error} | Реакцію не надіслано: {error} |

## Telegram in the browser

| English | Ukrainian |
| --- | --- |
| Telegram is open in another tab | Telegram відкрито в іншій вкладці |

## Telegram: logging in again for notifications

| English | Ukrainian |
| --- | --- |
| Some accounts have to log in again for these. | Для цього в деякі облікові записи треба ввійти знову. |
| Show accounts | Показати облікові записи |
| Telegram does not send native notifications to the login it has here. | Telegram не надсилає системних сповіщень для входу, який є тут. |
| Log in again for native notifications | Увійти знову заради системних сповіщень |
| This logs {title} in to Telegram once more on this phone. The login you have here approves it, so no phone number or code is needed. | Це ще раз виконає вхід {title} у Telegram на цьому телефоні. Його підтвердить вхід, який уже є тут, тож номер телефону й код не потрібні. |
| A new device will appear in Telegram’s list of devices. The old one stays there until you end it. Your chats and this app’s settings stay as they are. | У списку пристроїв Telegram з’явиться новий пристрій. Старий лишиться, доки ви його не завершите. Ваші чати й налаштування цієї програми не зміняться. |
| This account has two-step verification. Enter its password to finish. | У цього облікового запису ввімкнено двоетапну перевірку. Щоб завершити, введіть його пароль. |
| Password | Пароль |
| Logging in… | Вхід… |
| Log in | Увійти |

## Text of a message

| English | Ukrainian |
| --- | --- |
| Spoiler: tap to show | Спойлер: торкніться, щоб показати |

## The app as a whole: notices

| English | Ukrainian |
| --- | --- |
| Enter the code | Ввести код |
| Enter your e-mail address | Введіть свою електронну адресу |
| Enter your password | Введіть свій пароль |
| Video | Відео |
| Sticker | Стікер |
| Voice message | Голосове повідомлення |
| Video message | Відеоповідомлення |
| Audio file | Аудіофайл |
| {network} does not take such a file from here | {network} не приймає звідси таких файлів |
| Could not send a message: {error}. | Не вдалося надіслати повідомлення: {error}. |
| Telegram refused it | Telegram відмовив |
| That message could not be found in this chat. | Цього повідомлення в чаті не знайдено. |
| Read on this device only. In ghost mode {network} is not told, so your other devices still show it as unread. | Прочитано лише на цьому пристрої. У режимі привида {network} про це не дізнається, тож на інших ваших пристроях чат лишиться непрочитаним. |
| This message cannot be edited | Це повідомлення не можна редагувати |
| Video messages cannot be recorded here | Тут не можна записувати відеоповідомлення |
| Could not download the file. | Не вдалося завантажити файл. |
| Ghost mode is on: turn it off here to open this in Telegram | Увімкнено режим привида: вимкніть його тут, щоб відкрити це в Telegram |
| a chat | чат |
| Could not open the saved {networks} accounts. Restart the app to try again. | Не вдалося відкрити збережені облікові записи: {networks}. Перезапустіть програму, щоб спробувати ще раз. |
| Could not load chats. Try refreshing again. | Не вдалося завантажити чати. Спробуйте оновити ще раз. |
| This message cannot be opened from here | Звідси це повідомлення не можна відкрити |
| Copied to clipboard | Скопійовано |
| Saved to {where} | Збережено: {where} |
| Stickers added | Стікери додано |
| Stickers removed | Стікери прибрано |
| Could not load the messages: {error} | Не вдалося завантажити повідомлення: {error} |
| Switch to day theme | Увімкнути денну тему |
| Switch to night theme | Увімкнути нічну тему |

## The chat list, the head and menu of a chat

| English | Ukrainian |
| --- | --- |
| Personal | Особисті |
| Not sent | Не надіслано |
| Read | Прочитано |
| Delivered | Доставлено |
| Recording voice message | Запис голосового повідомлення |
| Recording video message | Запис відеоповідомлення |
| Release to cancel | Відпустіть, щоб скасувати |
| ‹ Slide to cancel | ‹ Проведіть, щоб скасувати |
| Record voice message | Записати голосове повідомлення |
| Record video message | Записати відеоповідомлення |
| Send voice message | Надіслати голосове повідомлення |
| Send video message | Надіслати відеоповідомлення |
| New messages | Нові повідомлення |
| Earlier messages | Попередні повідомлення |
| No messages yet | Повідомлень ще немає |
| Draft:  | Чернетка:  |
| Mentioned | Вас згадано |
| Marked unread | Позначено непрочитаним |
| Press Enter to search {names}. | Натисніть Enter, щоб шукати в {names}. |
| Could not search {names}. | Не вдалося виконати пошук у {names}. |
| On {names}, only the messages on this device are searched. | У {names} пошук охоплює лише повідомлення на цьому пристрої. |
| To search a server on {names}, open it. | Щоб шукати на сервері {names}, відкрийте його. |
| Messages on {names} cannot be searched here yet. | У {names} шукати повідомлення тут ще не можна. |
| Search results | Результати пошуку |
| Global search | Глобальний пошук |
| chat | чат |
| Public chat | Публічний чат |
| Message in {chat}: {text} | Повідомлення в чаті «{chat}»: {text} |
| You:  | Ви:  |
| All messages, by kind and day | Усі повідомлення за видом і днем |
| All messages in {account}, by kind and day | Усі повідомлення в {account} за видом і днем |
| Chat folders | Папки чатів |
| {folder}: {count} unread | {folder}: непрочитаних {count} |
| Select a chat to start messaging | Виберіть чат, щоб почати листування |
| Chat info | Про чат |
| muted | без звуку |
| {way}, end-to-end encrypted now | {way}, тепер із наскрізним шифруванням |
| Chat menu | Меню чату |
| Auto-delete | Автовидалення |
| Auto-delete menu | Меню автовидалення |
| Go to first message | Перейти до першого повідомлення |
| Create poll | Створити опитування |
| Loading older messages… | Завантаження давніших повідомлень… |
| Loading chats | Завантаження чатів |

## The look: a picture as the background

| English | Ukrainian |
| --- | --- |
| Sea | Море |
| Forest | Ліс |
| Plum | Слива |
| Brick | Цегла |
| Slate | Сланець |
| Mist | Туман |
| Meadow | Лука |
| Dusk | Сутінки |
| Sand | Пісок |
| Black and white | Чорне й біле |
| Small | Малий |
| Usual *(text size)* | Звичайний |
| Large | Великий |
| Largest | Найбільший |
| This picture could not be read. | Не вдалося прочитати це зображення. |
| This picture could not be used. | Не вдалося використати це зображення. |
| Chat theme | Тема чату |
| Both of you see it. | Її бачите ви обоє. |
| Usual *(chat theme)* | Звичайна |

## The paper clip menu

| English | Ukrainian |
| --- | --- |
| Photo or video | Фото або відео |
| Camera | Камера |
| File | Файл |
| Music | Музика |
| Poll | Опитування |
| Location | Місце |
| Contact | Контакт |
| Attach | Прикріпити |
| Close menu | Закрити меню |
| Attach menu | Меню вкладень |

## The record button

| English | Ukrainian |
| --- | --- |
| Hold to record audio. Click to switch to video. | Утримуйте, щоб записати аудіо. Клацніть, щоб перейти до відео. |
| Hold to record video. Click to switch to audio. | Утримуйте, щоб записати відео. Клацніть, щоб перейти до аудіо. |

## The window before sending files

| English | Ukrainian |
| --- | --- |
| Send {count} photos and videos | Надіслати {count} фото або відео / Надіслати {count} фото й відео |
| Send a photo | Надіслати фото |
| Send {count} photos | Надіслати {count} фото |
| Send a video | Надіслати відео |
| Send {count} videos | Надіслати {count} відео |
| Send a song | Надіслати пісню |
| Send {count} songs | Надіслати {count} пісню / Надіслати {count} пісні / Надіслати {count} пісень |
| Send a file | Надіслати файл |
| Send {count} files | Надіслати {count} файл / Надіслати {count} файли / Надіслати {count} файлів / Надіслати {count} файлу |
| Remove {file} | Прибрати: {file} |
| Edit {file} | Редагувати: {file} |
| Send as a file, nothing made smaller | Надіслати файлом, без зменшення |
| Covered until a tap | Приховати, доки не торкнуться |
| Once it is opened | Після відкриття |
| Caption | Підпис |

## Times to send at

| English | Ukrainian |
| --- | --- |
| Choose a date and a time | Виберіть дату й час |
| Choose a time in the future | Виберіть час у майбутньому |
| Choose a time within a year | Виберіть час у межах року |
| tomorrow at {time} | завтра о {time} |
| on {day} at {time} | {day} о {time} |
| When online | Коли з’явиться онлайн |
| Schedule | Запланувати |
| Send {at} | Надіслати {at} |

## Topics and comments: lines

| English | Ukrainian |
| --- | --- |
| Comments | Коментарі |
| Forum | Форум |
| closed | закрито |
| topic | тема |
| Leave a comment | Залишити коментар |
| {count} comments | {count} коментар / {count} коментарі / {count} коментарів / {count} коментаря |
| Could not open the comments: {error} | Не вдалося відкрити коментарі: {error} |

## Topics of a group

| English | Ukrainian |
| --- | --- |
| Draft | Чернетка |
| Topic {topic} | Тема: {topic} |
| Voice *(topic)* | Голосова |
| Closed *(topic)* | Закрито |
| Mark topic {topic} as read | Позначити тему прочитаною: {topic} |
| Change topic {topic} | Змінити тему: {topic} |
| Could not load topics | Не вдалося завантажити теми |
| No topics yet | Тем ще немає |
| Loading topics… | Завантаження тем… |
| Topics | Теми |
| topics | теми |
| {count} topics | {count} тема / {count} теми / {count} тем |
| New topic | Нова тема |

## Trimming a video

| English | Ukrainian |
| --- | --- |
| This video cannot be trimmed here | Це відео не можна обрізати тут |

## Unread counts

| English | Ukrainian |
| --- | --- |
| Unread *(messages)* | Є непрочитані |
| {count} unread | Непрочитаних: {count} |
| New *(unread)* | Нове |

## Video player

| English | Ukrainian |
| --- | --- |
| This video doesn't play here. | Це відео тут не відтворюється. |
| Only the sound plays here. | Тут відтворюється лише звук. |
| Save video | Зберегти відео |
| Video player | Відеопрогравач |
| Video controls | Керування відео |
| Volume | Гучність |
| Picture in picture | Картинка в картинці |
| Leave full screen | Вийти з повноекранного режиму |
| Full screen | На весь екран |
| Unmute *(sound)* | Увімкнути звук |
| Mute *(sound)* | Вимкнути звук |
| Playback speed {rate} | Швидкість відтворення {rate} |

## Video player: quality

| English | Ukrainian |
| --- | --- |
| Video quality | Якість відео |

## Voice messages as text

| English | Ukrainian |
| --- | --- |
| Hide text | Сховати текст |
| Show as text | Показати як текст |
| To read voice messages on this device, download the languages you need. | Щоб розпізнавати голосові повідомлення на цьому пристрої, завантажте потрібні мови. |
| Choose languages | Вибрати мови |
| This is in {name}, which is not downloaded yet. | Мова повідомлення — {name}; її ще не завантажено. |
| Download {name} ({size}) | Завантажити: {name} ({size}) |
| Transcribe again as | Розпізнати знову як |
| Transcribe again as… | Розпізнати знову як… |
| Stop reading | Зупинити розпізнавання |
| Voice message as text | Голосове повідомлення текстом |
| Reading… | Розпізнавання… |
| Waiting for the one before… | Чекає на попереднє… |
| Reading… {percent}% | Читання… {percent}% |
| No words recognized. | Слів не розпізнано. |
| Downloading… {done} of {size} | Завантаження… {done} з {size} |
| A newer model is there, {size} | Є новіша модель, {size} |
| On this device | На цьому пристрої |
| {size}, with {others} | {size}, разом із: {others} |
| Only {name} | Лише {name} |
| Update | Оновити |
| Download | Завантажити |
| {name} is written | {name}: письмо |
| Delete {size} | Видалити {size} |
| Delete all languages | Видалити всі мови |
| Forget the text kept | Забути збережений текст |
| Forget the {count} texts kept | Забути {count} збережений текст / Забути {count} збережені тексти / Забути {count} збережених текстів / Забути {count} збереженого тексту |
| Voice messages are read as text in the apps, not in a browser. | Голосові повідомлення розпізнаються як текст у програмах, а не в браузері. |
| Voice messages are read by | Хто розпізнає голосові повідомлення |
| Who reads them | Хто їх розпізнає |
| The recordings stay here. Works offline. | Записи лишаються тут. Працює без мережі. |
| This build has no recognizer of its own. | Ця збірка не має власного розпізнавача. |
| {networks}'s servers | Сервери {networks} |
| In {networks} chats only; other chats are read on this device. | Лише в чатах {networks}; в інших чатах розпізнає цей пристрій. |
| This build cannot read voice messages on the device. | Ця збірка не може розпізнавати голосові повідомлення на пристрої. |
| Hears which language it is. Off: only the languages ticked below. | Визначає мову на слух. Якщо вимкнено — лише мови, позначені нижче. |
| Downloaded from Telegram on Hugging Face when you press Download, and used on this device only. | Завантажуються від Telegram на Hugging Face, коли ви натискаєте «Завантажити», і використовуються лише на цьому пристрої. |
| Search languages | Пошук мов |

## Voice to text

| English | Ukrainian |
| --- | --- |
| Assamese | Асамська |
| Bashkir | Башкирська |
| Belarusian | Білоруська |
| Bosnian | Боснійська |
| Kurdish | Курдська |
| Odia | Орія |
| Tajik | Таджицька |
| Turkmen | Туркменська |
| Tatar | Татарська |
| Cantonese | Кантонська |
| Latin | Латиниця |
| Cyrillic | Кирилиця |
| None left for this account now. | Для цього облікового запису більше не лишилося. |
| {left} left. | Лишилося {left}. |
| {left} left, of up to {length} each. | Лишилося {left}, кожне до {length}. |

## What Telegram says no to

| English | Ukrainian |
| --- | --- |
| Telegram could not complete the request. | Telegram не зміг виконати запит. |
| Telegram does not take this e-mail address. Enter another one. | Telegram не приймає цієї електронної адреси. Введіть іншу. |
| The e-mail address is incorrect. Try again. | Електронна адреса неправильна. Спробуйте ще раз. |
| The code expired. Cancel and start again. | Термін дії коду минув. Скасуйте й почніть знову. |
| The code is incorrect. Try again. | Код неправильний. Спробуйте ще раз. |
| The password is incorrect. Try again. | Пароль неправильний. Спробуйте ще раз. |
| Telegram requires a wait before trying again. | Telegram просить зачекати перед новою спробою. |
| Check your Telegram API ID and hash. | Перевірте свої Telegram API ID і hash. |
| Enter your phone number with its country code. | Введіть номер телефону з кодом країни. |
| Telegram could not complete the request. Retry or cancel and start again. | Telegram не зміг виконати запит. Повторіть або скасуйте й почніть знову. |
| Could not save the file. | Не вдалося зберегти файл. |

## What a person is to you, and the buttons

| English | Ukrainian |
| --- | --- |
| The network gave an answer the page cannot read. | Мережа дала відповідь, яку сторінка не може прочитати. |
| Someone picked is no person to add. | Серед вибраних є хтось, кого не можна додати. |
| Could not leave the group: {reason} | Не вдалося вийти з групи: {reason} |
| Cancel request | Скасувати запит |
| Decline | Відхилити |
| Follow | Підписатися |
| Unfollow | Відписатися |
| Block | Заблокувати |
| Unblock | Розблокувати |
| Block {name}? | Заблокувати {name}? |
| Remove {name}? | Прибрати {name}? |
| Friends | Друзі |
| Following | Ви підписані |
| Asks to be friends | Хоче дружити |
| Blocked | Заблоковано |
| Could not open the chat | Не вдалося відкрити чат |
| The network did not do it | Мережа цього не зробила |

## What the field suggests

| English | Ukrainian |
| --- | --- |
| People to mention | Кого згадати |
| Hashtags | Хештеги |

## When an account is not connected

| English | Ukrainian |
| --- | --- |
| {name} wants you to confirm something on its own site. | {name} просить підтвердити щось на власному сайті. |
| I’ve done it | Готово |
| Try again | Спробувати ще раз |
| Chats not loaded | Чати не завантажено |
| Open {network} | Відкрити {network} |
| No archived chats | Немає архівованих чатів |
| No chats | Немає чатів |
| The chats could not be loaded. | Не вдалося завантажити чати. |
| Loading chats… | Завантаження чатів… |
| The chats show here once the account is connected. | Чати з’являться тут, коли обліковий запис з’єднається. |
| Messenger has no chats in this account’s inbox. Message requests are in Messenger only. | У вхідних цього облікового запису Messenger немає чатів. Запити на листування є лише в самому Messenger. |

## Who is typing

| English | Ukrainian |
| --- | --- |
| typing | друкує |
| recording a video | записує відео |
| sending a video | надсилає відео |
| recording a voice message | записує голосове повідомлення |
| sending a voice message | надсилає голосове повідомлення |
| sending a photo | надсилає фото |
| sending a file | надсилає файл |
| choosing a sticker | вибирає стікер |
| choosing a location | вибирає місце |
| choosing a contact | вибирає контакт |
| playing a game | грає в гру |
| recording a video message | записує відеоповідомлення |
| sending a video message | надсилає відеоповідомлення |
| Someone | Хтось |
| {name} is {doing}… | {name} {doing}… |
| {name} and {other} are typing… | {name} і {other} друкують… |
| {name} and {count} others are typing… | {name} і ще {count} друкують… |

## Who reacted, read or voted

| English | Ukrainian |
| --- | --- |
| Nobody yet | Ще нікого |

## Why nothing can be written

| English | Ukrainian |
| --- | --- |
| Text messages are not allowed here | Текстові повідомлення тут не дозволено |
| Photos are not allowed here | Фото тут не дозволено |
| Videos are not allowed here | Відео тут не дозволено |
| Files are not allowed here | Файли тут не дозволено |
| Music is not allowed here | Музику тут не дозволено |
| Voice messages are not allowed here | Голосові повідомлення тут не дозволено |
| Video messages are not allowed here | Відеоповідомлення тут не дозволено |
| Stickers and GIFs are not allowed here | Стікери та GIF тут не дозволено |
| Polls are not allowed here | Опитування тут не дозволено |
| Link previews are not allowed here | Попередній перегляд посилань тут не дозволено |
| Adding people is not allowed here | Додавати людей тут не дозволено |
| Pinning is not allowed here | Закріплювати тут не дозволено |
| Changing the group is not allowed here | Змінювати групу тут не дозволено |
| New topics are not allowed here | Нові теми тут не дозволено |
| Only admins can write here | Писати тут можуть лише адміністратори |
| An admin has stopped you from writing here | Адміністратор заборонив вам писати тут |
| You are no longer in this group | Ви більше не в цій групі |
| This topic is closed | Цю тему закрито |
| You blocked this person | Ви заблокували цю людину |
| This account was deleted | Цей обліковий запис видалено |
| This person takes messages only from their contacts | Ця людина приймає повідомлення лише від своїх контактів |
| Slow mode is on: one message at a time | Увімкнено повільний режим: по одному повідомленню |
| Slow mode: the next message can go in {time} | Повільний режим: наступне повідомлення можна надіслати через {time} |

## accountPushes

| English | Ukrainian |
| --- | --- |
| This phone has no address for notifications yet. It comes from an app such as Sunup. | Цей телефон ще не має адреси для сповіщень. Її дає програма на кшталт Sunup. |
| {network} took this phone’s address: {when}. | {network} має адресу цього телефону: {when}. |
| {network} did not take this phone’s address: {why}. | {network} не приймає адреси цього телефону: {why}. |
| {network} is given this phone’s address when it connects next. | {network} отримає адресу цього телефону під час наступного з’єднання. |
| No push has come yet. | Жодного push-сповіщення ще не було. |
| Last push: {when}. | Останнє push-сповіщення: {when}. |
| This phone shows no notifications of this account. | Цей телефон не показує сповіщень цього облікового запису. |
| Notifications on this phone | Сповіщення на цьому телефоні |

## chatPick

| English | Ukrainian |
| --- | --- |
| Search | Пошук |
| Pick {chat} | Вибрати: {chat} |
| Select {chat} | Позначити: {chat} |

## crash

| English | Ukrainian |
| --- | --- |
| The app closed unexpectedly | Програма несподівано закрилася |
| The report is on this device only. It names places in the app, nothing from your chats. | Звіт є лише на цьому пристрої. У ньому названо місця в програмі і нічого з ваших чатів. |
| Copy the report | Копіювати звіт |

## deleteChat

| English | Ukrainian |
| --- | --- |
| Leave group | Вийти з групи |
| Leave channel | Вийти з каналу |
| Delete chat | Видалити чат |

## emoji

| English | Ukrainian |
| --- | --- |
| Smileys & People | Смайли й люди |
| Animals & Nature | Тварини й природа |
| Food & Drink | Їжа й напої |
| Activity | Дозвілля |
| Travel & Places | Подорожі й місця |
| Objects | Предмети |
| Symbols | Символи |
| Flags | Прапори |

## forumView

| English | Ukrainian |
| --- | --- |
| Server name | Назва сервера |
| The server’s picture | Зображення сервера |
| Choose a picture | Вибрати зображення |
| No picture | Без зображення |
| What it is for | Для чого вона |
| Messages | Повідомлення |
| Posts, each with its own messages | Дописи, кожен зі своїми повідомленнями |
| Voice (here only its messages) | Голосова (тут лише її повідомлення) |
| Group of topics | Група тем |
| None | Немає |
| Groups of topics | Групи тем |
| What may be written in it | Що в ній можна писати |
| Delete topic | Видалити тему |
| No groups yet | Груп ще немає |
| Name of the group {name} | Назва групи {name} |
| The topics of a deleted group stay. | Теми видаленої групи залишаються. |
| New group’s name | Назва нової групи |
| Delete {name} with all that is written in it? It goes for everyone, and cannot be brought back. | Видалити {name} з усім, що там написано? Тема зникне для всіх, і повернути її не можна. |
| Delete {name} with all its topics and messages? It goes for everyone in it, and cannot be brought back. | Видалити {name} з усіма темами й повідомленнями? Сервер зникне для всіх, і повернути його не можна. |
| Delete server | Видалити сервер |

## ghost

| English | Ukrainian |
| --- | --- |
| Ghost mode could not be saved. It works now, but may be off when the app starts again. | Не вдалося зберегти режим привида. Зараз він діє, але після перезапуску програми може бути вимкнений. |

## incoming

| English | Ukrainian |
| --- | --- |
| Getting {files}… | Отримання: {files}… |
| It takes long: the file may have to come from the internet first. | Це триває довго: можливо, файл спершу має надійти з інтернету. |

## loginOver

| English | Ukrainian |
| --- | --- |
| This account is logged out, so nothing can be sent from it. | З цього облікового запису вийшли, тож надіслати з нього нічого не можна. |

## looks

| English | Ukrainian |
| --- | --- |
| Usual *(style)* | Звичайний |
| Rounded cards over a background | Заокруглені картки на тлі |
| Gallery | Галерея |
| Soft bubbles in a gradient, rings and room | М’які бульбашки з переливом, кільця й простір |
| Reference | Довідник |
| Thin lines and tight type, like documentation | Тонкі лінії та щільний текст, як у документації |
| Terminal | Термінал |
| Chats as a log, in letters of one width | Чати як журнал, літерами однакової ширини |
| Broadsheet | Газета |
| Serif letters on paper, rules instead of boxes | Літери із зарубками на папері, лінійки замість рамок |
| Blocks | Блоки |
| Heavy lines, hard shadows, loud colours | Грубі лінії, різкі тіні, яскраві кольори |

## mainMenu

| English | Ukrainian |
| --- | --- |
| Saved messages | Збережені повідомлення |
| Starred messages | Повідомлення із зіркою |
| Archived chats | Архівовані чати |
| Reminders and snoozed | Нагадування й відкладене |
| New chat | Новий чат |
| New channel | Новий канал |
| New server | Новий сервер |
| Your stories | Ваші історії |
| Your stories: {account} | Ваші історії: {account} |
| Add a story | Додати історію |
| Choose chats | Вибрати чати |
| Mark all as read | Позначити все прочитаним |
| Refresh chats | Оновити чати |
| Settings | Налаштування |
| Day mode | Денний режим |
| Menu | Меню |
| Build | Збірка |

## mediaFacts

| English | Ukrainian |
| --- | --- |
| The file did not open. | Файл не відкрився. |

## muteMenu

| English | Ukrainian |
| --- | --- |
| Unmute | Увімкнути звук |
| Muted | Без звуку |
| For an hour | На годину |
| Until… | До… |
| Until unmuted | Доки не ввімкну |

## outgoing

| English | Ukrainian |
| --- | --- |
| The app closed before it was sent | Програму закрито, перш ніж це було надіслано |

## phoneForm

| English | Ukrainian |
| --- | --- |
| Choose the country of the number | Виберіть країну номера |
| Enter your phone number | Введіть свій номер телефону |
| Unknown code | Невідомий код |
| Choose the country | Виберіть країну |
| Country | Країна |
| You can paste the whole number here too. | Сюди можна вставити й увесь номер. |
| Will be sent as | Буде надіслано як |
| Digits after the code: {count}, usually {usual}. | Цифр після коду: {count}, зазвичай {usual}. |
| Country code | Код країни |
| Search by name or code | Пошук за назвою або кодом |
| Countries found: {count} | Знайдено країн: {count} |
| Suggested | Пропоновані |
| All countries | Усі країни |
| No country by that name or code | Немає країни з такою назвою чи кодом |

## photoApps

| English | Ukrainian |
| --- | --- |
| {files} could not be read. | Не вдалося прочитати: {files}. |
| This app could not be opened | Не вдалося відкрити цю програму |
| Only the first {files} are taken; {over} more were picked. | Узято лише перші {files}; вибрано ще {over}. |
| More apps | Інші програми |
| Picked files | Вибрані файли |
| {files} could not be fetched. Check the connection and try again. | Не вдалося отримати: {files}. Перевірте з’єднання та спробуйте ще раз. |
| Go on with {files} | Продовжити: {files} |

## pictureLog

| English | Ukrainian |
| --- | --- |
| Pictures that failed: {count} | Помилки із зображеннями: {count} |
| The list is on this device only. It has the time, the kind of failure and the network, nothing from your chats. | Список є лише на цьому пристрої. У ньому час, вид помилки й мережа, і нічого з ваших чатів. |
| Copy the report about pictures | Копіювати звіт про зображення |

## playFiles

| English | Ukrainian |
| --- | --- |
| No app on this device opens this file. | На цьому пристрої жоден застосунок не відкриває цей файл. |

## profileFrame

| English | Ukrainian |
| --- | --- |
| Close profile | Закрити профіль |

## shareTargets

| English | Ukrainian |
| --- | --- |
| Off | Вимкнено |
| Pinned | Закріплено |
| Chosen | Вибрані |
| None are there now: streamer mode or the app lock hides the names of chats. | Зараз там немає жодного: режим стримера або блокування програми приховує назви чатів. |
| Android and its home screen then have the names and pictures of these chats. | Тоді Android і його головний екран матимуть назви та зображення цих чатів. |
| Move {chat} up | Перемістити вище: {chat} |
| Remove {chat} | Прибрати: {chat} |

## shownChatView

| English | Ukrainian |
| --- | --- |
| Not answered yet · {count} | Ще без відповіді · {count} |
| Not answered yet | Ще без відповіді |
| People you never answered. They do not notify, and are not told anything. Answer one, and the chat is among the others. | Люди, яким ви ще не відповідали. Сповіщень від них немає, і їм нічого не повідомляють. Дайте відповідь — і чат буде серед інших. |
| To {account} | Для {account} |
| Show {title} in chats | Показувати {title} серед чатів |
| Show in chats | Показувати серед чатів |
| Delete the chat with {title} | Видалити чат із {title} |
| Nobody waits here | Тут нікого немає |
| “You are now friends”, “joined Telegram” and other lines a network writes by itself. The chat comes back with the first message; until then the search and Contacts find it. | «Ви тепер друзі», «тепер у Telegram» та інші рядки, які мережа пише сама. Чат повернеться з першим повідомленням; доти його знайдуть пошук і Контакти. |
| They wait under “Not answered yet” over the chats of their network, without a number or a notification. People in your contacts stay in the list. Other networks do not say whether you ever answered. | Вони чекають у «Ще без відповіді» над чатами своєї мережі, без числа й сповіщення. Люди з ваших контактів лишаються у списку. Інші мережі не кажуть, чи ви колись відповідали. |
| In private chats: a post, a story, a link or a forwarded message without a word of their own. The chat stays in the list, without a number. | В особистих чатах: допис, історія, посилання чи переслане повідомлення без жодного власного слова. Чат лишається у списку, без числа. |

## storyPlaces

| English | Ukrainian |
| --- | --- |
| A bar with everyone who has stories. Off, a ring round someone’s picture shows they have some, and their profile has them. | Рядок з усіма, хто має історії. Якщо вимкнено, історії видно з кільця навколо фото, і вони є в профілі людини. |
| Story, {time} | Історія, {time} |

## stylePicker

| English | Ukrainian |
| --- | --- |
| Mira | Міра |
| Tea at seven? | Чай о сьомій? |
| Yes! | Так! |
| With cake. | З тортом. |

## undo

| English | Ukrainian |
| --- | --- |
| Chat archived | Чат перенесено до архіву |
| {count} chats archived | {count} чат перенесено до архіву / {count} чати перенесено до архіву / {count} чатів перенесено до архіву / {count} чату перенесено до архіву |
| Chat taken out of the Archive | Чат повернуто з архіву |
| {count} chats taken out of the Archive | {count} чат повернуто з архіву / {count} чати повернуто з архіву / {count} чатів повернуто з архіву / {count} чату повернуто з архіву |

## who

| English | Ukrainian |
| --- | --- |
| The network does not say who this is. | Мережа не каже, хто це. |
| The network does not say who {name} is, so there is no profile. | Мережа не каже, хто це ({name}), тож профілю немає. |
| The network tells no more about them. | Більше мережа про цю людину не розповідає. |

## writer

| English | Ukrainian |
| --- | --- |
| Write as {account} | Писати як {account} |
| Write as | Писати як |
| May not write here | Не може тут писати |

## Said by the core: Every network

| English | Ukrainian |
| --- | --- |
| Not an account | Це не обліковий запис |
| Not a chat of this account | Це не чат цього облікового запису |
| The account is not logged in | В обліковий запис не ввійдено |
| The new login could not be saved | Не вдалося зберегти новий вхід |
| The old login could not be kept | Не вдалося зберегти старий вхід |
| The account's files could not be removed | Не вдалося видалити файли облікового запису |
| This account is already logged in | У цей обліковий запис уже ввійдено |
| This network has no login window | Ця мережа не має вікна входу |
| This login has ended. Start it again | Цей вхід завершено. Почніть знову |
| The network did not answer. Try again | Мережа не відповіла. Спробуйте ще раз |
| The login stopped. Start it again | Вхід зупинено. Почніть знову |
| The network did not answer | Мережа не відповіла |
| This message is not on this device | Цього повідомлення немає на цьому пристрої |
| The message is not there any more | Цього повідомлення вже немає |
| That message has not been sent yet | Це повідомлення ще не надіслано |
| There is nothing to send | Немає що надсилати |
| This kind of file cannot be sent here | Файли такого виду тут надсилати не можна |
| Files cannot be sent to be seen once here | Тут не можна надсилати файли для одного перегляду |
| This many files cannot be sent together here | Стільки файлів разом тут надіслати не можна |
| The file could not be read | Не вдалося прочитати файл |
| The file is empty | Файл порожній |
| Only your own messages can be edited | Редагувати можна лише власні повідомлення |
| Messages cannot be deleted for everyone on this network | У цій мережі не можна видаляти повідомлення для всіх |
| Only your own messages can be deleted for everyone | Для всіх можна видаляти лише власні повідомлення |
| No such file | Такого файлу немає |
| The file is too big to send here | Файл завеликий, щоб надіслати його тут |
| The file could not be kept | Не вдалося зберегти файл |
| Nothing was sent | Нічого не надіслано |
| This network's links have no end and no limit of their own | Посилання цієї мережі не мають ні терміну, ні обмеження |
| A group needs a name | Групі потрібна назва |
| A contact needs a number | Контакту потрібен номер |
| This button is not there any more | Цієї кнопки вже немає |
| Only for messages of your own | Лише для ваших власних повідомлень |
| The file did not arrive whole | Файл надійшов не повністю |
| Could not make the account's directory | Не вдалося створити папку облікового запису |
| Could not save the account | Не вдалося зберегти обліковий запис |
| The saved account cannot be read | Не вдалося прочитати збережений обліковий запис |
| The folder is not there any more | Цієї папки вже немає |
| A folder needs a name | Папці потрібна назва |
| This network has no channels or bots | У цій мережі немає каналів і ботів |
| A folder needs a chat, or a kind of chats | Папці потрібен чат або вид чатів |
| The folders have changed. Try again | Папки змінилися. Спробуйте ще раз |
| This message cannot be forwarded | Це повідомлення не можна переслати |
| This network does not say where a message was forwarded from | Ця мережа не каже, звідки переслано повідомлення |
| The chat with yourself is not here | Чату із собою тут немає |
| The app closed before it was sent | Програму закрито, перш ніж це було надіслано |
| This login asks for no code here | Цей вхід не потребує коду тут |
| The chat did not open | Чат не відкрився |
| The chat is not here any more | Цього чату тут уже немає |
| This chat can only be deleted for you | Цей чат можна видалити лише для себе |
| Polls here stay open until they are closed | Опитування тут відкриті, доки їх не закриють |
| This network shows who voted | Ця мережа показує, хто голосував |
| A poll needs a question | Опитуванню потрібне запитання |
| A poll needs two answers or more | Опитуванню потрібно щонайменше два варіанти |
| The poll is not there any more | Цього опитування вже немає |
| This poll is closed | Це опитування закрито |
| This poll takes one answer | У цьому опитуванні можна вибрати один варіант |
| The poll has no such answer | В опитуванні немає такого варіанта |
| Only who asked can close a poll | Закрити опитування може лише той, хто його створив |
| This network logs in on its own page | Вхід у цю мережу відбувається на її власній сторінці |
| Messages cannot be edited here | Повідомлення тут не можна редагувати |
| Messages cannot be deleted here | Повідомлення тут не можна видаляти |
| Chats cannot be muted here | Тут не можна вимикати звук чатів |
| Chats cannot be archived here | Тут не можна архівувати чати |
| Other devices are logged out on your phone | Вийти на інших пристроях можна на вашому телефоні |
| This group needs an invite link | Для цієї групи потрібне посилання-запрошення |
| This network has no channels | У цій мережі немає каналів |
| Your own part in the group is for others to change | Вашу роль у групі можуть змінити лише інші |
| This network has no slow mode | У цій мережі немає повільного режиму |
| That sticker is not there any more | Цього стікера вже немає |
| The sticker could not be read | Не вдалося прочитати стікер |
| The account's chats cannot be read | Не вдалося прочитати чати облікового запису |
| A chat cannot be kept | Не вдалося зберегти чат |
| A message cannot be kept | Не вдалося зберегти повідомлення |
| Write something first | Спершу напишіть щось |
| It is no longer in the list | Цього вже немає в списку |
| It is being sent | Це вже надсилається |
| Choose a time in the future | Виберіть час у майбутньому |
| Choose an earlier time | Виберіть раніший час |
| That is not a place on the map | Такого місця на карті немає |
| There is no such day | Такого дня немає |
| The file could not be read. | Не вдалося прочитати файл. |
| This kind of message cannot be sent to another network yet. | Повідомлення такого виду ще не можна надіслати в іншу мережу. |
| There is nothing in this message to send. | У цьому повідомленні немає що надсилати. |
| This sticker cannot be sent from the browser. | Цей стікер не можна надіслати з браузера. |
| No contacts were found in this file. | У цьому файлі контактів не знайдено. |
| This file is from a newer version of the app. Update the app here first. | Цей файл із новішої версії програми. Спершу оновіть програму тут. |
| This contacts file is damaged. | Цей файл контактів пошкоджений. |
| This contact is no longer here. | Цього контакту тут більше немає. |
| This network has no contacts of a phone. | Ця мережа не має контактів телефона. |
| This network cannot say which contacts it has. | Ця мережа не може сказати, які контакти в неї є. |
| The saved login cannot be read. Log in again | Не вдалося прочитати збережений вхід. Увійдіть знову |
| Not sent: the app was not running then | Не надіслано: програма тоді не працювала |
| The app stopped while sending this: look in the chat whether it is there | Програма зупинилася під час надсилання: перевірте в чаті, чи воно там |
| This chat now goes by RCS | Тепер цей чат іде через RCS |
| This chat now goes by SMS and MMS | Тепер цей чат іде через SMS і MMS |
| This message is not sent yet. | Це повідомлення ще не надіслано. |
| This message is still scheduled. | Це повідомлення ще заплановане. |
| Photo | Фото |
| Video | Відео |
| Sticker | Стікер |
| Voice message | Голосове повідомлення |
| Video message | Відеоповідомлення |
| Audio | Аудіо |
| File | Файл |
| Contact | Контакт |
| Poll | Опитування |
| Game | Гра |
| Call | Дзвінок |
| Missed call | Пропущений дзвінок |
| Deleted message | Видалене повідомлення |
| Story | Історія |
| Attachment | Вкладення |
| 📍 Location | 📍 Місце |
| 📍 Live location | 📍 Геопозиція наживо |
| Message | Повідомлення |
| View once: open it on your phone | Для одного перегляду: відкрийте на телефоні |
| Missed video call | Пропущений відеодзвінок |
| Your call was not answered | Немає відповіді на ваш дзвінок |
| Your video call was not answered | Немає відповіді на ваш відеодзвінок |
| Album | Альбом |
| Media | Медіа |
| Secret chat | Секретний чат |

## Said by the core: Discord

| English | Ukrainian |
| --- | --- |
| Discord takes a PNG, JPEG, GIF or WebP picture | Discord приймає зображення PNG, JPEG, GIF або WebP |
| That would log this app out: nothing was done | Це завершило б вхід у цій програмі, тож нічого не зроблено |
| This account may not see what the admins did here | Цей обліковий запис не може бачити, що тут робили адміністратори |
| The bot has turned this button off | Бот вимкнув цю кнопку |
| This button does nothing this app knows | Ця кнопка не робить нічого відомого цій програмі |
| The button is gone | Кнопки вже немає |
| No bot here has this command | Жоден бот тут не має такої команди |
| Discord asks for a captcha for this. Do it in Discord itself. | Discord вимагає для цього пройти перевірку (captcha). Зробіть це в самому Discord. |
| Discord wants you to confirm something on its own site first | Discord хоче, щоб ви спершу щось підтвердили на його сайті |
| This account may not plan events here | Цей обліковий запис не може планувати тут події |
| Discord wants to know where the event is | Discord хоче знати, де відбудеться подія |
| This invite is to add a friend, not a chat | Це запрошення — додати друга, а не чат |
| This server asks questions before it lets anyone in. Join it in Discord itself. | Перед вступом цей сервер ставить запитання. Приєднайтеся до нього в самому Discord. |
| Joined, but Discord has not listed the server yet. It will come by itself. | Ви приєдналися, але Discord ще не показав сервер у списку. Він з’явиться сам. |
| This account may invite nobody here | Цей обліковий запис не може нікого сюди запрошувати |
| This account may not see who is banned | Цей обліковий запис не може бачити, кого заблоковано |
| Discord is still listing the members: try again in a moment | Discord ще складає список учасників: спробуйте за мить |
| Discord logs in with a QR code, on its own page, or with a pasted token | У Discord входять за QR-кодом, на його власній сторінці або зі вставленим токеном |
| Discord asks for what it wants typed on its own page | Усе, що треба ввести, Discord питає на власній сторінці |
| Discord did not say yet who this is | Discord ще не сказав, хто це |
| Discord asks for your password to change the username: do that in Discord itself | Щоб змінити ім’я користувача, Discord просить ваш пароль: зробіть це в самому Discord |
| Discord did not say which login is this app: nothing was done | Discord не сказав, який вхід належить цій програмі, тож нічого не зроблено |
| This is changed in Discord itself | Це змінюють у самому Discord |
| A Discord bot needs no start | Бота Discord не треба запускати |
| Only a server has posts | Дописи є лише на сервері |
| Discord has threads in servers only | У Discord гілки є лише на серверах |
| There is no such event | Такої події немає |
| A group DM plans no events | У груповому чаті не планують подій |
| This account cannot see that chat. | Цей обліковий запис не бачить цього чату. |
| A Discord server is joined by an invite link | До сервера Discord приєднуються за посиланням-запрошенням |
| This is no invite link of Discord | Це не посилання-запрошення Discord |
| The server went away again | Сервер знову зник |
| This invite link is broken or has expired. | Це посилання-запрошення хибне або застаріло. |
| Discord tells who is silenced only to those who manage the server | Discord показує, кому заборонено писати, лише тим, хто керує сервером |
| Discord sets this for a channel, not for a server | Discord задає це для каналу, а не для сервера |
| Discord's servers have roles of their own: give one in Discord itself | Сервери Discord мають власні ролі: дайте роль у самому Discord |
| Discord silences someone whole: leave no kind of message ticked | Discord забороняє писати повністю: не лишайте позначеним жодного виду повідомлень |
| A ban does not end by itself on Discord | Блокування в Discord не закінчується саме |
| Only a server has names of its own | Власні імена є лише на сервері |
| This is not a GIF of Discord's | Це не GIF із Discord |
| Discord keeps GIFs of its panel only | Discord зберігає лише GIF зі своєї панелі |
| Discord refused this login. | Discord відмовив у цьому вході. |
| This is not a Discord token. Copy the value of the authorization header. | Це не токен Discord. Скопіюйте значення заголовка authorization. |
| This message is not in the chat any more. | Цього повідомлення вже немає в чаті. |
| Discord account is not logged in | В обліковий запис Discord не ввійдено |
| Discord has not said who this account is yet. | Discord ще не сказав, чий це обліковий запис. |
| Discord deletes no chat for the other side | Discord не видаляє чат для іншої сторони |
| Discord did not say what your bio is | Discord не сказав, що у вас написано «Про себе» |
| Discord lists the members of group DMs only | Discord показує учасників лише групових чатів |
| Nobody is followed on Discord | У Discord ні на кого не підписуються |
| Discord has no quizzes | У Discord немає вікторин |
| Discord shows who voted | Discord показує, хто голосував |
| A poll runs for at most 32 days | Опитування триває щонайбільше 32 дні |
| QR login timed out before confirmation | Час на вхід за QR-кодом минув до підтвердження |
| Discord asks for your password for this. Do it in Discord itself. | Discord просить для цього ваш пароль. Зробіть це в самому Discord. |
| This account may not do that here | Цей обліковий запис не може робити цього тут |
| Discord is getting this search ready. Try again in a minute. | Discord готує цей пошук. Спробуйте ще раз за хвилину. |
| Discord's settings of this account could not be read | Не вдалося прочитати налаштування Discord цього облікового запису |
| The settings changed on another device: try again | Налаштування змінилися на іншому пристрої: спробуйте ще раз |
| This server has no stickers here. | На цьому сервері немає стікерів. |
| A server's stickers come and go with being in the server. | Стікери сервера є, лише доки ви на сервері. |
| Discord does not say where this came from. | Discord не каже, звідки це. |
| You may not start one here: the server does not let you | Ви не можете почати її тут: сервер не дозволяє |
| Threads start in a text channel or a forum | Гілки починають у текстовому каналі або на форумі |
| Write the post's text | Напишіть текст допису |
| Discord did not say what it started | Discord не сказав, що саме створено |
| Unknown device | Невідомий пристрій |
| The bot has turned this menu off | Бот вимкнув це меню |
| This menu works only in Discord's own app | Це меню працює лише в самому Discord |
| This menu wants several choices at once, which works only in Discord's own app | Це меню потребує кількох варіантів одразу, що працює лише в самому Discord |
| This is for adults only, which Discord does not let here | Це лише для дорослих, тому Discord не дозволяє цього тут |
| You may not use this here | Ви не можете користуватися цим тут |
| The bot did not answer | Бот не відповів |
| The bot asks to fill in a form, which works only in Discord's own app | Бот просить заповнити форму, що працює лише в самому Discord |
| Discord keeps only the current picture | Discord зберігає лише поточне зображення |
| Discord logged this account out. Log in again under Accounts. | Discord завершив вхід цього облікового запису. Увійдіть знову в розділі «Облікові записи». |
| Discord is not connected yet. | Discord ще не під’єднано. |
| Discord login session not found | Сеанс входу Discord не знайдено |
| Discord topic not found | Гілку Discord не знайдено |
| Only DMs and group DMs are closed or marked here | Закрити або позначити тут можна лише особисті й групові чати |
| Discord did not say who this is | Discord не сказав, хто це |
| The DM is not there any more | Цього особистого чату вже немає |
| This is not a Discord sticker. | Це не стікер Discord. |
| Discord does not let this account read these messages. | Discord не дозволяє цьому обліковому запису читати ці повідомлення. |
| Discord asks to wait before more is loaded. Try again later. | Discord просить зачекати, перш ніж завантажувати далі. Спробуйте пізніше. |
| Discord has trouble at the moment. Try again later. | У Discord зараз неполадки. Спробуйте пізніше. |
| Discord did not give these messages. | Discord не надав цих повідомлень. |
| Discord cannot be reached. Check the connection. | Discord недоступний. Перевірте з’єднання. |
| This server is your own: delete it, or give it to someone else in Discord itself. | Цей сервер ваш: видаліть його або передайте комусь іншому в самому Discord. |
| The server is made, but Discord has not listed it yet. It will come by itself. | Сервер створено, але Discord ще не показав його у списку. Він з’явиться сам. |
| Only its owner can delete a server | Видалити сервер може лише його власник |
| Discord did not say what it made | Discord не сказав, що саме створено |
| Discord's invites let in 1, 5, 10, 25, 50 or 100 people, or any number | Запрошення Discord впускають 1, 5, 10, 25, 50 чи 100 людей або скільки завгодно |
| A Discord group cannot become a server | Група Discord не може стати сервером |
| This is no server of the account's | Цього сервера немає серед серверів облікового запису |
| There is no such category | Такої категорії немає |
| A channel is renamed in its server's list | Канал перейменовують у списку його сервера |
| Give the group a name | Дайте групі назву |
| The link would have ended already | Термін дії цього посилання вже минув би |
| Thinking… | Думає… |
| Message of a new kind | Повідомлення нового виду |
| Message of an app | Повідомлення програми |
| A poll ended | Опитування завершено |
| Choose… | Вибрати… |
| The thread is on a message of the channel | Ця гілка — до повідомлення каналу |
| The server is no longer shown in Server Discovery | Сервер більше не показується в Server Discovery |
| The server is shown in Server Discovery again | Сервер знову показується в Server Discovery |
| The server may leave Server Discovery soon | Сервер незабаром може зникнути із Server Discovery |
| Discord suggests to invite people here | Discord радить запросити сюди людей |

## Said by the core: Google Chat

| English | Ukrainian |
| --- | --- |
| Google Chat went silent | Google Chat замовк |
| Google Chat did not say whose account this is | Google Chat не сказав, чий це обліковий запис |
| Google Chat did not confirm the message | Google Chat не підтвердив повідомлення |
| A message with this file cannot be changed here | Повідомлення з цим файлом тут змінити не можна |
| There is no message to mark unread | Немає повідомлення, щоб позначити його непрочитаним |
| Finding people on Google Chat is not here yet: open a chat with them in Google Chat | Шукати людей у Google Chat тут ще не можна: відкрийте чат із ними в Google Chat |
| Google does not say who this is | Google не каже, хто це |
| Write to them first in Google Chat: this app starts no chats there yet | Спершу напишіть їм у Google Chat: ця програма ще не починає там чатів |
| The picture has no address | Зображення не має адреси |
| Google has ended this login. Log in again | Google завершив цей вхід. Увійдіть знову |
| Google Chat closed the connection | Google Chat закрив з’єднання |
| Google Chat does not answer | Google Chat не відповідає |
| Google Chat did not take the file | Google Chat не прийняв файл |
| Google Chat did not give the file | Google Chat не віддав файл |
| Google Chat gave an answer this app cannot read | Google Chat дав відповідь, яку ця програма не може прочитати |
| Google Chat's page has changed | Сторінка Google Chat змінилася |

## Said by the core: Google Messages

| English | Ukrainian |
| --- | --- |
| Your phone gave an answer this app cannot read | Ваш телефон дав відповідь, яку ця програма не може прочитати |
| Your phone uses another Google account for messages now. Try again | Ваш телефон тепер використовує для повідомлень інший обліковий запис Google. Спробуйте ще раз |
| Your phone uses other keys now. Log out and pair again | Ваш телефон тепер використовує інші ключі. Вийдіть і створіть пару знову |
| Your phone did not take the reaction | Ваш телефон не прийняв реакцію |
| Your phone did not delete the message | Ваш телефон не видалив повідомлення |
| A text conversation is deleted on your phone only | Текстову розмову видаляють лише на вашому телефоні |
| People can only be added here and taken out | Тут людей можна лише додавати й вилучати |
| Only blocking is done about a number | Із номером тут можна лише заблокувати його |
| There is no conversation with them. Do it on the phone | Розмови з ними немає. Зробіть це на телефоні |
| This button does nothing here | Ця кнопка тут нічого не робить |
| This chat does not go by RCS now, and the answer cannot go another way | Цей чат зараз не йде через RCS, а інакше відповісти не можна |
| Your phone does not have this file any more | Цього файлу вже немає на вашому телефоні |
| Google no longer has this file | У Google вже немає цього файлу |
| Google Messages is not your phone's texting app | Google Messages — не основна програма для SMS на вашому телефоні |
| Your phone did not take the message | Ваш телефон не прийняв повідомлення |
| Your phone did not change the chat | Ваш телефон не змінив чат |
| The file could not be encrypted | Не вдалося зашифрувати файл |
| The file came damaged | Файл надійшов пошкодженим |
| Not an address | Це не адреса |
| Google did not end the login | Google не завершив вхід |
| Google did not take this computer in. Try again | Google не прийняв цей комп’ютер. Спробуйте ще раз |
| Only a group of RCS can be changed | Змінювати можна лише групу RCS |
| A group's name has 100 characters at most | Назва групи має щонайбільше 100 символів |
| They are in this group already | Ця людина вже в групі |
| Your phone did not add them | Ваш телефон не додав цю людину |
| They are not in this group any more | Цієї людини вже немає в групі |
| Your phone did not take them out of the group | Ваш телефон не вилучив цю людину з групи |
| Your phone does not have this chat any more | На вашому телефоні вже немає цього чату |
| SMS and MMS do not say who has read them | SMS і MMS не кажуть, хто їх прочитав |
| This contact has no number | У цього контакту немає номера |
| Your phone does not know them any more: look for them by number | Ваш телефон уже не знає цієї людини: шукайте її за номером |
| You blocked them. Unblock them first | Ви заблокували цю людину. Спершу розблокуйте |
| This chat is with the spam. Take it out of there first | Цей чат у спамі. Спершу приберіть його звідти |
| Choose at least two people for a group | Для групи виберіть щонайменше двох людей |
| Nobody can leave an MMS group. Mute it, or delete it on this account | Вийти з групи MMS не можна. Вимкніть її звук або видаліть її в цьому обліковому записі |
| Your phone did not leave the group | Ваш телефон не вийшов із групи |
| Your phone does not have this picture any more | На вашому телефоні вже немає цього зображення |
| This device is not paired with the phone any more | Цей пристрій більше не в парі з телефоном |
| Google did not renew the login | Google не поновив вхід |
| Google did not take the file | Google не прийняв файл |
| Where you are is shared from your phone only | Показати, де ви, можна лише з вашого телефона |
| Use this button on your phone | Скористайтеся цією кнопкою на телефоні |
| The saved pairing cannot be read. Pair again | Не вдалося прочитати збережену пару. Створіть пару знову |
| Your phone does not have this SIM card any more | У вашому телефоні вже немає цієї SIM-карти |
| An RCS group stays with the number you are in it with | Група RCS лишається з тим номером, з яким ви в ній |
| This chat is not here any more | Цього чату тут уже немає |
| Your phone answered in a way this app does not know | Ваш телефон відповів у спосіб, якого ця програма не знає |
| Your phone does not answer. Check that it is on and connected to the internet | Ваш телефон не відповідає. Перевірте, чи він увімкнений і під’єднаний до інтернету |
| Google Messages is open in another browser. Chats go on here once you send something | Google Messages відкрито в іншому браузері. Чати продовжаться тут, коли ви щось надішлете |
| This would go as SMS or MMS, which your carrier may charge for. Allow SMS and MMS for this account first | Це пішло б як SMS або MMS, за які оператор може брати плату. Спершу дозвольте SMS і MMS для цього облікового запису |
| RCS is off on your phone or not connected yet, so this would go as SMS or MMS, which your carrier may charge for. Turn RCS on in Google Messages on the phone, or allow SMS and MMS for this account | RCS на вашому телефоні вимкнено або ще не під’єднано, тож це пішло б як SMS або MMS, за які оператор може брати плату. Увімкніть RCS у Google Messages на телефоні або дозвольте SMS і MMS для цього облікового запису |
| This sender takes no answers | Цей відправник не приймає відповідей |
| Your phone does not answer, so nothing was sent: while SMS and MMS are not allowed, the app first asks it whether the chat goes by RCS | Ваш телефон не відповідає, тому нічого не надіслано: поки SMS і MMS не дозволено, програма спершу питає його, чи чат іде через RCS |
| Your phone does not answer. This goes once it is back | Ваш телефон не відповідає. Це піде, коли він повернеться |
| This is an emergency number. Write to it on the phone itself | Це номер екстреної служби. Напишіть на нього із самого телефона |
| Sending was cancelled on your phone | Надсилання скасовано на вашому телефоні |
| It is too large to be sent | Це завелике, щоб надіслати |
| They have no RCS any more | У цієї людини вже немає RCS |
| Your phone could not send it and does not try again | Ваш телефон не зміг надіслати це й більше не пробує |
| It arrived, but could not be decrypted there | Воно надійшло, але там його не вдалося розшифрувати |
| They have no encryption any more, so it was not sent | У цієї людини вже немає шифрування, тому це не надіслано |
| It did not reach them | До цієї людини це не дійшло |
| Your phone is not allowed to send this | Вашому телефону не дозволено надсилати це |
| Your phone could not encrypt it | Ваш телефон не зміг зашифрувати це |
| Your phone could not send it | Ваш телефон не зміг надіслати це |
| Google did not accept this login. Log in again | Google не прийняв цей вхід. Увійдіть знову |
| The window was logged in to more than one Google account. Log in again with only the one that is on your phone | У вікні ввійдено в кілька облікових записів Google. Увійдіть знову лише в той, що на вашому телефоні |
| No phone uses Google Messages with this Google account. On the phone, open Google Messages, tap your picture, then Device pairing, and choose this account. Then log in again | Жоден телефон не використовує Google Messages із цим обліковим записом Google. На телефоні відкрийте Google Messages, торкніться свого фото, тоді Device pairing і виберіть цей обліковий запис. Потім увійдіть знову |
| Device pairing is off for this Google account. On the phone, open Google Messages, tap your picture, then Device pairing, and choose this account. Then log in again | Для цього облікового запису Google вимкнено Device pairing. На телефоні відкрийте Google Messages, торкніться свого фото, тоді Device pairing і виберіть цей обліковий запис. Потім увійдіть знову |
| Your phone did not answer. Check that it is on and connected to the internet, open Google Messages on it, and log in again | Ваш телефон не відповів. Перевірте, чи він увімкнений і під’єднаний до інтернету, відкрийте на ньому Google Messages і ввійдіть знову |
| No emoji was tapped on the phone in time. Log in again | На телефоні вчасно не торкнулися емодзі. Увійдіть знову |
| Another emoji was tapped on the phone. Log in again, and tap the one shown here | На телефоні торкнулися іншого емодзі. Увійдіть знову й торкніться того, що показано тут |
| The pairing was cancelled on the phone | Створення пари скасовано на телефоні |
| On the phone, the pairing was turned down as somebody else's | На телефоні створення пари відхилено як чуже |
| Another pairing was begun meanwhile. Log in again | Тим часом почато створення іншої пари. Увійдіть знову |
| Your phone did not take this app for Google's own web page, and pairs only with that. Trying again will not help until the app is updated | Ваш телефон не прийняв цю програму за вебсторінку Google, а пару він створює лише з нею. Нова спроба не допоможе, доки програму не оновлено |
| Your phone and this app could not agree on their keys. Close Google Messages on the phone, open it again, and log in again | Ваш телефон і ця програма не узгодили ключі. Закрийте Google Messages на телефоні, відкрийте знову й увійдіть ще раз |
| Your phone could not show its question. Update Google Messages and Google Play services on it in the Play Store, then log in again | Ваш телефон не зміг показати запитання. Оновіть на ньому Google Messages і сервіси Google Play у Play Маркеті, а тоді ввійдіть знову |
| Your phone does not wait for the emoji any more. Open Google Messages on it and log in again | Ваш телефон більше не чекає на емодзі. Відкрийте на ньому Google Messages і ввійдіть знову |
| Your phone wants to pair in a way this app does not know yet | Ваш телефон хоче створити пару в спосіб, якого ця програма ще не знає |
| This time Google asked for the result of its own page's check (code 49). Its check ran here, but Google did not accept the result | Цього разу Google попросив результат перевірки на своїй сторінці (код 49). Перевірку виконано тут, але Google не прийняв її результат |
| The phone was not paired. The login to Google itself stays on this device for a week, so that the next try needs no password | Пару з телефоном не створено. Вхід у сам Google лишається на цьому пристрої на тиждень, тож для наступної спроби пароль не потрібен |
| The login stopped, and nothing of it is kept | Вхід зупинено, і нічого з нього не збережено |
| Your phone did not make the group. Check that everyone in it has a mobile number | Ваш телефон не створив групу. Перевірте, чи в кожного в ній є мобільний номер |
| Your phone did not begin this conversation. Check the number | Ваш телефон не почав цю розмову. Перевірте номер |
| Google asked for the result of its own page's check (code 49) | Google попросив результат перевірки на своїй сторінці (код 49) |
| Google does not let this Google account use Messages on a computer. A work or school account, or a child's, may need its administrator or parent | Google не дозволяє цьому обліковому запису користуватися Повідомленнями на комп’ютері. Робочому, навчальному або дитячому обліковому запису може знадобитися дозвіл адміністратора або батьків |

## Said by the core: Instagram

| English | Ukrainian |
| --- | --- |
| Instagram did not send it on | Instagram не переслав це |
| Instagram sent no stickers | Instagram не надіслав стікерів |
| Instagram sent no GIFs | Instagram не надіслав GIF |
| Instagram did not say who this is | Instagram не сказав, хто це |
| Instagram makes a group of at least two other people | Instagram створює групу щонайменше з двома іншими людьми |
| Instagram did not accept the reaction | Instagram не прийняв реакцію |
| Instagram does not say where this came from. | Instagram не каже, звідки це. |
| Instagram has no such setting here | В Instagram немає такого налаштування тут |
| Instagram names nobody for this | Instagram нікого для цього не називає |
| Instagram's panel has these stickers no more | На панелі Instagram уже немає цих стікерів |
| Instagram's stickers are the same for everybody | Стікери Instagram однакові для всіх |
| Instagram logs in on its own page, or with a pasted session | В Instagram входять на його власній сторінці або зі вставленим сеансом |
| Instagram asks for codes on its own page | Коди Instagram питає на власній сторінці |
| Instagram cannot take a story reaction back | Instagram не може забрати реакцію на історію |
| Instagram sent no notes | Instagram не надіслав нотаток |
| Instagram did not take the note | Instagram не прийняв нотатку |
| Instagram kept the note | Instagram лишив нотатку |
| Instagram does not show this message any more | Instagram більше не показує цього повідомлення |
| There is no text to translate | Немає тексту для перекладу |
| Instagram cannot send this message on | Instagram не може переслати це повідомлення |
| Instagram does not say who the group's admins are | Instagram не каже, хто адміністратори групи |
| Instagram adds people you have a chat with | Instagram додає людей, з якими у вас є чат |
| They are not in this group | Цієї людини немає в групі |
| Instagram's groups have admins and members only | У групах Instagram є лише адміністратори й учасники |
| Instagram stopped working with this connection. The app starts a new one within the hour, or when you try again. | Instagram перестав працювати з цим з’єднанням. Програма почне нове протягом години або коли ви спробуєте ще раз. |
| There is no chat with them yet: Instagram makes one with the first message, written in Instagram | Чату з цією людиною ще немає: Instagram створює його з першим повідомленням, написаним в Instagram |
| Whether your online status is on could not be read | Не вдалося дізнатися, чи ввімкнено ваш статус у мережі |
| Instagram has this sticker in its panel no more | Цього стікера вже немає на панелі Instagram |
| Instagram's page did not load | Сторінка Instagram не завантажилася |
| Instagram deletes a chat for you alone, not for the others | Instagram видаляє чат лише для вас, а не для інших |
| Instagram edits a message only in the first 15 minutes | Instagram дає редагувати повідомлення лише в перші 15 хвилин |
| Instagram edited the message but no longer shows it | Instagram відредагував повідомлення, але більше його не показує |
| Instagram unsends a message for everyone, not for you alone | Instagram скасовує надсилання для всіх, а не лише для вас |
| Instagram's profile page has no user | На сторінці профілю Instagram немає користувача |
| Instagram's profile page names no bio | На сторінці профілю Instagram немає розділу «Про себе» |
| Instagram did not take the answer | Instagram не прийняв відповідь |
| Instagram kept the setting as it was | Instagram лишив налаштування як було |
| Instagram sent no chat themes | Instagram не надіслав тем чату |
| Instagram did not take the theme | Instagram не прийняв тему |
| Instagram did not accept the login. | Instagram не прийняв вхід. |
| Instagram could not be reached. | Не вдалося зв’язатися з Instagram. |
| Instagram answered with an error. | Instagram відповів помилкою. |
| Instagram answered in a way this app does not understand. | Instagram відповів у спосіб, якого ця програма не розуміє. |
| This device could not keep the Instagram account. | Цей пристрій не зміг зберегти обліковий запис Instagram. |
| Instagram asks for something on its own page. | Instagram просить щось зробити на його сторінці. |
| This group is not in the list any more | Цієї групи вже немає в списку |
| Instagram does not offer this theme any more | Instagram більше не пропонує цієї теми |
| Instagram does not offer its usual look here. Choose a theme | Instagram не пропонує тут звичайного вигляду. Виберіть тему |
| Instagram logged this account out. Log in again under Accounts. | Instagram завершив вхід цього облікового запису. Увійдіть знову в розділі «Облікові записи». |
| Instagram is not connected yet. | Instagram ще не під’єднано. |
| Open the chat again, then try once more. | Відкрийте чат знову й спробуйте ще раз. |
| Instagram account is not open | Обліковий запис Instagram не відкрито |
| People you follow and anyone you message see when you are online or last were. Turned off, you do not see it of others either. | Люди, на яких ви підписані, і всі, кому ви пишете, бачать, коли ви онлайн або були востаннє. Якщо вимкнути, ви теж не бачитимете цього в інших. |
| Reel | Reel |
| Shared link | Посилання |
| Shared post | Поширений допис |

## Said by the core: LinkedIn

| English | Ukrainian |
| --- | --- |
| LinkedIn did not say whose account this is | LinkedIn не сказав, чий це обліковий запис |
| LinkedIn ended the connection | LinkedIn завершив з’єднання |
| LinkedIn asks for the login again | LinkedIn знову просить увійти |
| LinkedIn deletes a conversation for you only | LinkedIn видаляє розмову лише для вас |
| Finding people on LinkedIn is not here yet: open a conversation with them | Шукати людей у LinkedIn тут ще не можна: відкрийте розмову з ними |
| LinkedIn has not shown this person here yet | LinkedIn ще не показав тут цієї людини |
| LinkedIn did not say who is in this group | LinkedIn не сказав, хто в цій групі |
| Write to them first on LinkedIn: this app starts no conversations there yet | Спершу напишіть їм у LinkedIn: ця програма ще не починає там розмов |
| LinkedIn no longer has this file | У LinkedIn уже немає цього файлу |
| LinkedIn fell silent | LinkedIn замовк |
| LinkedIn has ended this login. Log in again | LinkedIn завершив цей вхід. Увійдіть знову |
| LinkedIn wants you to do something on its page first | LinkedIn хоче, щоб ви спершу щось зробили на його сторінці |
| LinkedIn asks for fewer requests. Try again later | LinkedIn просить менше запитів. Спробуйте пізніше |
| LinkedIn led nowhere | LinkedIn нікуди не привів |
| LinkedIn answered with another page | LinkedIn відповів іншою сторінкою |
| LinkedIn gave an answer this app cannot read | LinkedIn дав відповідь, яку ця програма не може прочитати |
| LinkedIn did not answer the question | LinkedIn не відповів на запитання |
| LinkedIn did not take the file | LinkedIn не прийняв файл |
| LinkedIn gave no address for this file | LinkedIn не дав адреси цього файлу |
| LinkedIn did not give the file | LinkedIn не віддав файл |
| LinkedIn does not take replies in this conversation | LinkedIn не приймає відповідей у цій розмові |
| LinkedIn did not confirm the message | LinkedIn не підтвердив повідомлення |

## Said by the core: Media behind a link

| English | Ukrainian |
| --- | --- |
| Instagram shows this post only to signed-in accounts | Instagram показує цей допис лише тим, хто ввійшов |
| Instagram refused the account's session | Instagram відмовив сеансу облікового запису |
| Instagram sent the login page (rate limit for logged-out visits, or a private post) | Instagram надіслав сторінку входу (обмеження для відвідувачів без входу або приватний допис) |
| TikTok marks this post as not for every audience | TikTok позначив цей допис як не для всіх |
| TikTok sent the login page | TikTok надіслав сторінку входу |

## Said by the core: Messenger

| English | Ukrainian |
| --- | --- |
| Restoring earlier messages is not available in this version. | У цій версії не можна відновити попередні повідомлення. |
| A restore is already running. | Відновлення вже триває. |
| Messenger has no backup of this account's encrypted chats. | У Messenger немає резервної копії зашифрованих чатів цього облікового запису. |
| This backup has no PIN. Use the recovery code instead. | У цієї копії немає PIN-коду. Скористайтеся кодом відновлення. |
| The PIN is 6 digits. Nothing was sent. | PIN-код має 6 цифр. Нічого не надіслано. |
| The recovery code is 40 letters and digits. Nothing was sent. | Код відновлення має 40 літер і цифр. Нічого не надіслано. |
| Messenger did not say how many PIN attempts are left, so the PIN was not sent. Use the recovery code instead. | Messenger не сказав, скільки спроб лишилося, тому PIN-код не надіслано. Скористайтеся кодом відновлення. |
| Messenger's PIN check could not be verified, so the PIN was not sent. | Не вдалося перевірити службу PIN-кодів Messenger, тому PIN-код не надіслано. |
| Messenger's answer to the PIN could not be verified, so the restore stopped. It may have used one PIN attempt. Nothing was tried again. | Не вдалося перевірити відповідь Messenger на PIN-код, тому відновлення зупинено. Можливо, одну спробу використано. Повторних спроб не було. |
| The PIN check did not finish. It may have used one PIN attempt. Nothing was tried again. | Перевірка PIN-коду не завершилася. Можливо, одну спробу використано. Повторних спроб не було. |
| Messenger did not accept this recovery code. | Messenger не прийняв цей код відновлення. |
| The backup could not be opened with this recovery code. | Не вдалося відкрити копію цим кодом відновлення. |
| Messenger refused to add this device to the backup. | Messenger відмовився додати цей пристрій до копії. |
| Adding this device to the backup did not finish. Choose "Finish" to try once more: the PIN or code is not needed again. | Додавання цього пристрою до копії не завершилося. Виберіть «Завершити», щоб спробувати ще раз: PIN-код або код більше не потрібні. |
| There is no unfinished restore. Start again. | Незавершеного відновлення немає. Почніть знову. |
| The backup this device was added to is gone. Restore again. | Копії, до якої додано цей пристрій, уже немає. Відновіть знову. |
| Facebook did not accept the login. Log in again. | Facebook не прийняв вхід. Увійдіть знову. |
| Messenger could not be reached. Try again later. | Не вдалося зв’язатися з Messenger. Спробуйте пізніше. |
| Messenger answered in a way this app does not understand. | Messenger відповів у спосіб, якого ця програма не розуміє. |
| Messenger refused the request. | Messenger відмовив у запиті. |
| This device could not keep the backup's keys. | Цей пристрій не зміг зберегти ключі копії. |
| Messenger takes edits within fifteen minutes of the sending | Messenger дає редагувати повідомлення протягом п’ятнадцяти хвилин після надсилання |
| Messenger did not acknowledge the message | Messenger не підтвердив повідомлення |
| Older messages show once Messenger is connected. | Старіші повідомлення з’являться, коли Messenger під’єднається. |
| Facebook asks for something on its own page first | Facebook спершу просить щось зробити на його сторінці |
| Messenger did not say that it has the message | Messenger не сказав, що отримав повідомлення |
| Messenger did not answer | Messenger не відповів |
| Messenger edits a message five times, within 15 minutes of sending it | Messenger дає редагувати повідомлення п’ять разів, протягом 15 хвилин після надсилання |
| Messenger logs in on Facebook's own page, or with a pasted session | У Messenger входять на сторінці Facebook або зі вставленим сеансом |
| Messenger asks for codes on Facebook's own page | Коди Messenger питає на сторінці Facebook |
| Messenger account is not connected | Обліковий запис Messenger не під’єднано |
| Messenger deletes a chat for you only; the other side keeps theirs | Messenger видаляє чат лише для вас; в іншої сторони він лишається |
| Facebook's follows and blocking are not offered here | Підписок і блокування Facebook тут немає |
| Messenger has not said yet who is in this group | Messenger ще не сказав, хто в цій групі |
| There is no chat with them yet: Messenger makes one with the first message, written in Messenger | Чату з цією людиною ще немає: Messenger створює його з першим повідомленням, написаним у Messenger |
| This account was removed. | Цей обліковий запис прибрано. |
| Facebook logged this account out. Log in again under Accounts. | Facebook завершив вхід цього облікового запису. Увійдіть знову в розділі «Облікові записи». |
| Messenger is not connected yet. | Messenger ще не під’єднано. |
| Messenger stopped working with this connection. The app starts a new one within the hour, or when you try again. | Messenger перестав працювати з цим з’єднанням. Програма почне нове протягом години або коли ви спробуєте ще раз. |
| The saved Messenger accounts could not be read. | Не вдалося прочитати збережені облікові записи Messenger. |
| Messenger removes a message for everyone here, not for you alone | Messenger видаляє повідомлення тут для всіх, а не лише для вас |
| That PIN is wrong. 1 attempt is left. | Неправильний PIN-код. Лишилася 1 спроба. |
| That PIN is wrong. It used one attempt. | Неправильний PIN-код. Використано одну спробу. |
| Facebook did not accept the login | Facebook не прийняв вхід |
| Messenger could not be reached | Не вдалося зв’язатися з Messenger |
| Messenger answered with an error | Messenger відповів помилкою |
| Messenger answered in a way this app does not understand | Messenger відповів у спосіб, якого ця програма не розуміє |
| This device could not keep the Messenger account | Цей пристрій не зміг зберегти обліковий запис Messenger |
| Messenger moved this chat to an end-to-end encrypted one. Write to the person there | Messenger переніс цей чат у чат із наскрізним шифруванням. Напишіть людині там |
| Messenger did not take the message | Messenger не прийняв повідомлення |
| Messenger account is not open | Обліковий запис Messenger не відкрито |

## Said by the core: Signal

| English | Ukrainian |
| --- | --- |
| Signal has no friends or followers | У Signal немає друзів і підписників |
| This device does not have the group yet | На цьому пристрої ще немає цієї групи |
| The group has no link now | Група зараз не має посилання |
| They do not ask to come in any more | Ця людина більше не просить її впустити |
| Sending on Signal is off for now: a fault in its library would add wrong contacts on your phone | Надсилання в Signal поки вимкнено: через помилку в бібліотеці Signal на телефоні з’являлися б зайві контакти |
| Signal wants to know you are a person. Send a message from your phone first | Signal хоче переконатися, що ви людина. Спершу надішліть повідомлення з телефона |
| This person is not on Signal any more | Цієї людини вже немає в Signal |
| You are not in this group any more | Ви більше не в цій групі |
| This device is not linked any more | Цей пристрій більше не зв’язано |
| Too many messages for now. Wait a while | Забагато повідомлень. Зачекайте трохи |
| This account has as many linked devices as Signal allows. Unlink one on your phone first | Цей обліковий запис має стільки зв’язаних пристроїв, скільки дозволяє Signal. Спершу від’єднайте один на телефоні |
| Signal allows no more linking for now. Wait a while before the next try | Signal поки не дозволяє зв’язувати пристрої. Зачекайте трохи перед наступною спробою |
| Signal cannot be reached. Check the connection, then try again | Не вдалося зв’язатися із Signal. Перевірте з’єднання й спробуйте ще раз |
| Signal has stopped. Open the app again | Signal зупинився. Відкрийте програму знову |
| The code was not scanned. Try again | Код не відскановано. Спробуйте ще раз |
| Signal links by QR code | Signal зв’язують за QR-кодом |
| This is not a group | Це не група |
| Signal does not know this message | Signal не знає цього повідомлення |
| Signal on this device does not know them | Signal на цьому пристрої не знає цієї людини |
| Only a photo or a video can be seen once | Для одного перегляду можна надіслати лише фото або відео |
| What is seen once has no caption on Signal | У Signal медіа для одного перегляду не мають підпису |
| A sent file's caption cannot be edited here | Підпис надісланого файлу тут не можна редагувати |
| Signal has no picture for them any more | У Signal вже немає фото цієї людини |
| The file is not on this device any more | Цього файлу вже немає на цьому пристрої |
| What your phone shares cannot be read | Не вдалося прочитати те, чим ділиться ваш телефон |
| Signal keeps notes on people only | У Signal нотатки є лише про людей |
| Signal puts all private chats in a folder, or only those chosen | Signal додає до папки всі приватні чати або лише вибрані |
| The name is too long for Signal | Ця назва задовга для Signal |
| The note is too long for Signal | Ця нотатка задовга для Signal |
| You may not change this group | Ви не можете змінювати цю групу |
| Too many changes for now. Wait a while | Забагато змін. Зачекайте трохи |
| Signal answers no more searches for now. Wait a while | Signal поки не відповідає на пошук. Зачекайте трохи |
| Signal allows this once they have answered you | Signal дозволить це, коли ця людина вам відповість |
| Signal did not answer in time. Try again | Signal не відповів вчасно. Спробуйте ще раз |
| Signal could not search for this number. Try again | Signal не вдалося виконати пошук за цим номером. Спробуйте ще раз |
| Nobody can be found by this number. They may not be on Signal, or may not want to be found by it | За цим номером нікого не знайдено. Можливо, цієї людини немає в Signal або вона не дозволяє шукати себе за номером |
| Write the number with its country code, such as +380 | Напишіть номер із кодом країни, наприклад +380 |
| The group was changed, but could not be read again. Try again | Групу змінено, але не вдалося прочитати її знову. Спробуйте ще раз |
| Only a group's picture can be changed | Змінити можна лише зображення групи |
| Signal's answer cannot be read | Не вдалося прочитати відповідь Signal |
| The invitation was taken back | Запрошення відкликано |
| You are the group's only admin. Make someone else an admin first | Ви єдиний адміністратор групи. Спершу призначте адміністратором когось іншого |
| Your phone has not shared this chat yet. Try again later | Ваш телефон ще не передав цей чат. Спробуйте пізніше |
| Signal has no such setting here | У Signal немає такого налаштування тут |
| Signal pins four chats at most | Signal закріплює щонайбільше чотири чати |
| Your phone has not shared its settings yet | Ваш телефон ще не передав свої налаштування |
| Another device was changing the same. Try again | Інший пристрій саме змінював те саме. Спробуйте ще раз |
| Only admins can pin messages in this group | У цій групі закріплювати повідомлення можуть лише адміністратори |
| A poll on Signal has ten answers at most | Опитування в Signal має щонайбільше десять варіантів |
| A poll's question and answers have 100 characters at most on Signal | У Signal запитання й варіанти опитування мають щонайбільше 100 символів |
| Signal needs a first name | Для Signal потрібне ім’я |
| A Signal username ends in a dot and digits, like ada.42. Leave them out, and Signal picks some | Ім’я користувача Signal закінчується крапкою й цифрами, як-от ada.42. Не пишіть їх, і Signal вибере їх сам |
| Someone has this username already | Це ім’я користувача вже зайняте |
| The username is too long for Signal | Ім’я користувача задовге для Signal |
| A Signal username has at least 3 characters before the dot | Ім’я користувача Signal має щонайменше 3 символи перед крапкою |
| A Signal username has at most 32 characters before the dot | Ім’я користувача Signal має щонайбільше 32 символи перед крапкою |
| A Signal username cannot start with a digit | Ім’я користувача Signal не може починатися з цифри |
| A Signal username has only Latin letters, digits and underscores before the dot | В імені користувача Signal перед крапкою можуть бути лише латинські літери, цифри й підкреслення |
| After the dot a Signal username has 01 to 99, or a longer number that starts with no 0 | Після крапки в імені користувача Signal стоїть число від 01 до 99 або довше, що не починається з 0 |
| Signal changes no more usernames for now. Wait a while | Signal поки що більше не змінює імен користувача. Зачекайте трохи |
| Signal's answer about the username cannot be read | Відповідь Signal про ім’я користувача не вдалося прочитати |
| Signal has another username than your phone shares. Open Signal on your phone, then try again | У Signal інше ім’я користувача, ніж передає ваш телефон. Відкрийте Signal на телефоні й спробуйте ще раз |
| Signal found no free digits for this name. Try again, or another name | Signal не знайшов вільних цифр для цього імені. Спробуйте ще раз або візьміть інше ім’я |
| Signal has that on your phone only | У Signal це є лише на вашому телефоні |
| That is nobody on Signal | У Signal такої людини немає |
| They are in the group already | Ця людина вже в групі |
| They are invited already | Цю людину вже запрошено |
| Signal's groups have admins and members only | У групах Signal є лише адміністратори й учасники |
| They are not in the group | Цієї людини немає в групі |
| They are kept out already | Цій людині вже закрито доступ |
| On Signal members write everything, or only admins write | У Signal учасники пишуть усе або пишуть лише адміністратори |
| This invite link does not work any more | Це посилання-запрошення більше не діє |
| The group is so already | Група вже така |
| Only admins write in this group | У цій групі пишуть лише адміністратори |
| This is no link to a Signal group | Це не посилання на групу Signal |
| That is no Signal sticker pack: use its signal.art link | Це не набір стікерів Signal: скористайтеся його посиланням signal.art |
| The story is not there any more | Цієї історії вже немає |
| They take no answers to this story | Автор не приймає відповідей на цю історію |
| Answers to a group's story are only seen in Signal's own app | Відповіді на історію групи видно лише в самому Signal |
| An answer to a story cannot be taken back here | Відповідь на історію тут не можна забрати |
| Signal does not know it | Signal цього не знає |
| Signal did not answer | Signal не відповів |
| Your phone has a new key for your profile and has not shared it yet. Open Signal on your phone, then try again | Ваш телефон має новий ключ до вашого профілю й ще не поділився ним. Відкрийте Signal на телефоні, а тоді спробуйте ще раз |
| Signal would not take this change | Signal не прийняв цієї зміни |

## Said by the core: Slack

| English | Ukrainian |
| --- | --- |
| Slack does not take this app's token any more | Slack більше не приймає токен цієї програми |
| Slack gave no connection | Slack не дав з’єднання |
| Slack gave an answer this app cannot read | Slack дав відповідь, яку ця програма не може прочитати |
| Slack asks for fewer requests. Try again in a minute | Slack просить менше запитів. Спробуйте за хвилину |
| Slack did not give the file | Slack не віддав файл |
| This is the bot's token. Take the User OAuth Token, which begins with xoxp- | Це токен бота. Візьміть User OAuth Token, що починається з xoxp- |
| The User OAuth Token is missing. It begins with xoxp- | Немає User OAuth Token. Він починається з xoxp- |
| The App-Level Token is missing. It begins with xapp- | Немає App-Level Token. Він починається з xapp- |
| Slack logs in with the keys of a Slack app | У Slack входять із ключами застосунку Slack |
| Slack does not take this User OAuth Token (xoxp-) | Slack не приймає цей User OAuth Token (xoxp-) |
| Slack does not take this App-Level Token (xapp-) | Slack не приймає цей App-Level Token (xapp-) |
| The App-Level Token needs the scope connections:write | App-Level Token потребує дозволу connections:write |
| Slack did not say whose token this is | Slack не сказав, чий це токен |
| The login of this account is not on this device | Входу цього облікового запису немає на цьому пристрої |
| Slack ended the connection | Slack завершив з’єднання |
| Slack's events ended | Події Slack припинилися |
| Slack did not confirm the message | Slack не підтвердив повідомлення |
| Slack has no such reaction | У Slack немає такої реакції |
| Socket Mode is switched off in your Slack app's settings | У налаштуваннях вашого застосунку Slack вимкнено Socket Mode |
| Slack did not make the channel | Slack не створив канал |
| Slack did not open the chat | Slack не відкрив чат |
| Slack does not answer | Slack не відповідає |
| Slack fell silent | Slack замовк |
| Slack closed the connection | Slack закрив з’єднання |
| Your Slack app lacks a permission. Make it again from the link at login | Вашому застосунку Slack бракує дозволу. Створіть його знову за посиланням зі сторінки входу |
| This is not the token Slack wants here. Check which is which | Це не той токен, який тут потрібен Slack. Перевірте, який із них який |
| The workspace does not let you write here | Робочий простір не дозволяє вам писати тут |
| This thread is closed | Цю гілку закрито |
| This channel is archived | Цей канал в архіві |
| You are not in this channel any more | Ви більше не в цьому каналі |
| The message is too long for Slack | Повідомлення задовге для Slack |
| Slack does not let you edit this message | Slack не дозволяє вам редагувати це повідомлення |
| Slack does not let you delete this message | Slack не дозволяє вам видалити це повідомлення |
| The workspace does not take such files | Робочий простір не приймає таких файлів |
| The message has as many reactions as Slack allows | У повідомленні вже стільки реакцій, скільки дозволяє Slack |
| A channel of this name is there already | Канал із такою назвою вже є |
| You are the last one in this channel, and Slack keeps it with you | Ви останні в цьому каналі, і Slack не дає вам вийти |
| Slack does not know someone you chose | Slack не знає когось із вибраних |
| The workspace's administrator does not allow this | Адміністратор робочого простору цього не дозволяє |
| Another device uses the same Slack app, so each of them gets only a part of the messages. Make one Slack app for each device, and log in again here with the new app's keys | Інший пристрій використовує той самий застосунок Slack, тому кожен із них отримує лише частину повідомлень. Створіть окремий застосунок Slack для кожного пристрою й увійдіть тут знову з ключами нового |

## Said by the core: Voice messages as text

| English | Ukrainian |
| --- | --- |
| This recording has no sound. | У цьому записі немає звуку. |
| The model could not be saved: is there room on this device? | Не вдалося зберегти модель: чи є місце на цьому пристрої? |
| The model could not be downloaded. Check the connection and try again. | Не вдалося завантажити модель. Перевірте з’єднання й спробуйте ще раз. |
| What was downloaded is not the model it should be, so it was deleted. | Завантажено не ту модель, тому її видалено. |
| Download this language first. | Спершу завантажте цю мову. |
| This language is not written that way. | Цією мовою так не пишуть. |
| This build has no speech recogniser. | Ця збірка не має розпізнавача мовлення. |
| This language is being downloaded already. | Ця мова вже завантажується. |
| The models could not be deleted. | Не вдалося видалити моделі. |
| This recording cannot be recognised. | Не вдалося розпізнати цей запис. |
| The speech model is not on this device any more. | Моделі мовлення вже немає на цьому пристрої. |
| The speech model cannot be read. Delete it and download it again. | Не вдалося прочитати модель мовлення. Видаліть її й завантажте знову. |
| This recording cannot be read. | Не вдалося прочитати цей запис. |
| This could not be saved on this device. | Не вдалося зберегти це на цьому пристрої. |
| There is no model for this language. | Для цієї мови немає моделі. |
| This device is too busy to recognise speech. | Цей пристрій надто зайнятий, щоб розпізнавати мовлення. |

## Said by the core: Telegram

| English | Ukrainian |
| --- | --- |
| Telegram does not let this message be sent on | Telegram не дозволяє пересилати це повідомлення |
| This is no chat with one person | Це не чат з однією людиною |
| Comments have no pinned messages of their own | Коментарі не мають власних закріплених повідомлень |
| Telegram still has the old bio. Try again. | У Telegram досі старий текст «Про себе». Спробуйте ще раз. |
| This chat is not with a bot | Це не чат із ботом |
| Telegram would not add everyone to the group (their privacy) | Telegram додав до групи не всіх (через їхню приватність) |
| Only the group's owner can delete it for everyone | Видалити групу для всіх може лише її власник |
| Telegram did not accept the approval. Try again later. | Telegram не прийняв підтвердження. Спробуйте пізніше. |
| Telegram asked for a code instead. | Telegram натомість попросив код. |
| The new session closed. | Новий сеанс закрився. |
| Telegram did not answer in time | Telegram не відповів вчасно |
| Telegram did not finish the login | Telegram не завершив вхід |
| Start again: the new session is not waiting for a password. | Почніть знову: новий сеанс не чекає на пароль. |
| The account is already logging in again. | Обліковий запис уже входить знову. |
| The new session did not close. | Новий сеанс не закрився. |
| The new session is another account's. | Новий сеанс належить іншому обліковому запису. |
| The account's session did not close. | Сеанс облікового запису не закрився. |
| The session is not logged in. | У сеансі не виконано вхід. |
| That device is not logged in any more. | На цьому пристрої вхід уже завершено. |
| Not one of the choices | Такого варіанта немає |
| The bot asks for the account's password. Use a Telegram app for this. | Бот просить пароль облікового запису. Скористайтеся для цього програмою Telegram. |
| This writes to the bot from inside another chat, which this app does not do. | Це пише боту з іншого чату, а ця програма такого не робить. |
| Enter the task | Введіть справу |
| This is no checklist | Це не список справ |
| Telegram asked for a code during a QR check | Telegram попросив код під час перевірки QR-коду |
| Telegram has no login window | Telegram не має вікна входу |
| Create your Telegram account in an official app first. | Спершу створіть обліковий запис Telegram в офіційній програмі. |
| Telegram asks for Telegram Premium to send this number a code. Log in by QR code, or in an official app first. | Щоб надіслати код на цей номер, Telegram вимагає Telegram Premium. Увійдіть за QR-кодом або спершу в офіційній програмі. |
| QR login link was not accepted | Посилання для входу за QR-кодом не прийнято |
| Login expired. Add the account again. | Термін входу минув. Додайте обліковий запис знову. |
| Telegram is still starting | Telegram ще запускається |
| Telegram takes no keys | Telegram не приймає ключів |
| A name is needed. | Потрібне ім’я. |
| No such colour | Такого кольору немає |
| Telegram keeps notes on people only | У Telegram нотатки є лише про людей |
| Telegram lists the members of groups only | Telegram показує учасників лише груп |
| Telegram has nothing to do about a channel here | Із каналом тут нічого зробити не можна |
| Telegram has no friend requests or following | У Telegram немає запитів у друзі й підписок |
| Telegram shares a live location for a minute to a day | Telegram транслює геопозицію від хвилини до доби |
| Not a live location | Це не геопозиція наживо |
| The live location has ended | Трансляцію геопозиції завершено |
| Enter a question | Введіть запитання |
| Add at least two options | Додайте щонайменше два варіанти |
| Two options are the same | Два варіанти однакові |
| Enter the option | Введіть варіант |
| A poll takes pictures only | До опитування можна додати лише зображення |
| The time at which you read a message in a private chat. That it was read shows all the same, unless ghost mode is on. Without it you do not see others' times either. | Час, коли ви прочитали повідомлення в приватному чаті. Те, що його прочитано, видно все одно, якщо не ввімкнено режим привида. Без цього ви теж не бачите часу в інших. |
| Telegram does not offer this choice | Telegram не має такого варіанта |
| Telegram has no such setting | У Telegram немає такого налаштування |
| No such person | Такої людини немає |
| The proxy's address must be numbers, such as 192.0.2.1. Look the name up first. | Адреса проксі має складатися з чисел, наприклад 192.0.2.1. Спершу дізнайтеся адресу за назвою. |
| The proxy needs a port. | Проксі потрібен порт. |
| This is not an MTProto proxy's secret. | Це не секрет проксі MTProto. |
| No such proxy | Такого проксі немає |
| Telegram does not answer through this proxy. | Telegram не відповідає через цей проксі. |
| This is not the name of a server. | Це не назва сервера. |
| No address was found for this name. | Для цієї назви адреси не знайдено. |
| The message is too old: Telegram no longer says when | Повідомлення надто давнє: Telegram уже не каже, коли |
| They hide when they read messages | Ця людина приховує, коли читає повідомлення |
| You hide your own last seen or read time, so Telegram does not show you theirs | Ви приховуєте час свого відвідування або читання, тому Telegram не показує вам чужий |
| Telegram says this only for a few days, and in small groups | Telegram каже це лише кілька днів і в малих групах |
| Telegram gives a chat to another owner elsewhere | Передати чат іншому власникові в Telegram можна в іншому місці |
| There is no chat in this folder you can invite others to | У цій папці немає чату, до якого ви можете запрошувати |
| This is nobody on Telegram | У Telegram такої людини немає |
| This is no secret chat | Це не секретний чат |
| There is no speech in this message. | У цьому повідомленні немає мовлення. |
| Telegram is not running | Telegram не запущено |
| Telegram did not answer in time. | Telegram не відповів вчасно. |
| The bot did not answer. Try again later. | Бот не відповів. Спробуйте пізніше. |
| This button is no longer there | Цієї кнопки вже немає |
| Telegram lists no current session | Telegram не показує поточного сеансу |
| No such device | Такого пристрою немає |
| Paying is not possible in this app | У цій програмі не можна платити |
| The story is gone, or is not for this account | Історії вже немає, або вона не для цього облікового запису |
| This invite link has expired. | Термін дії цього посилання-запрошення минув. |
| The message is not available. | Повідомлення недоступне. |
| Your request to join was declined. | Ваш запит на вступ відхилено. |
| A bot must approve new members here. Join from Telegram's app. | Нових учасників тут має схвалити бот. Приєднайтеся з програми Telegram. |
| You are in too many groups and channels. Leave some to join this one. | Ви в надто багатьох групах і каналах. Вийдіть із кількох, щоб приєднатися. |
| This group is full. | Ця група заповнена. |
| This chat is private. | Це приватний чат. |
| You were removed from this chat. | Вас вилучили з цього чату. |
| Too many attempts. Try again later. | Забагато спроб. Спробуйте пізніше. |
| Username is invalid | Неправильне ім’я користувача |
| Chat not found | Чат не знайдено |
| The account is moving to its new login. Try again in a moment. | Обліковий запис переходить на новий вхід. Спробуйте за мить. |
| The account was hidden by the user | Обліковий запис приховано |
| The original message is not available | Початкове повідомлення недоступне |
| This channel is private | Це приватний канал |
| This group is private | Це приватна група |
| Telegram lets only Premium accounts change the colour of their name. | Telegram дозволяє змінювати колір імені лише обліковим записам Premium. |
| Telegram sends only a contact with a number | Telegram надсилає лише контакт із номером |
| The poll is not sent yet | Опитування ще не надіслано |
| The poll is scheduled | Опитування заплановано |
| Voting is not available in your country | У вашій країні голосування недоступне |
| Only members of the chat for more than a day can vote | Голосувати можуть лише ті, хто в чаті довше за добу |
| You cannot vote in this poll | Ви не можете голосувати в цьому опитуванні |
| Choose the correct answer | Виберіть правильну відповідь |
| Whom you do not let see it, you do not see it of either: Telegram shows both sides only a rough time. | Якщо ви комусь цього не показуєте, то й самі цього в нього не бачите: Telegram показує обом лише приблизний час. |
| Telegram lets only Premium accounts refuse voice and video messages. | Telegram дозволяє відмовлятися від голосових і відеоповідомлень лише обліковим записам Premium. |
| Whoever has your number in their contacts. | Кожен, у кого ваш номер є в контактах. |
| Only people can be named here | Тут можна додати лише людей |
| Contacts, and Premium accounts, when it is not everyone. | Контакти й облікові записи Premium, якщо це не всі. |
| Telegram lets only Premium accounts change this. | Telegram дозволяє змінювати це лише обліковим записам Premium. |
| The saved proxies cannot be read, so Telegram stays offline. Choose a proxy again, or none. | Не вдалося прочитати збережені проксі, тому Telegram лишається офлайн. Виберіть проксі знову або вимкніть його. |
| The proxies could not be saved | Не вдалося зберегти проксі |
| This app logged in less than a day ago. Telegram lets it log out other devices only after 24 hours. | У цю програму ввійдено менше доби тому. Telegram дозволяє їй завершувати вхід на інших пристроях лише через 24 години. |
| The code has expired. Take the new one the device shows. | Термін дії коду минув. Візьміть новий, який показує пристрій. |
| Telegram does not know this login link. | Telegram не знає цього посилання для входу. |
| Someone has this username already. | Це ім’я користувача вже зайняте. |
| This username is taken: it is for sale on Telegram's own market. | Це ім’я користувача зайняте: його продають на ринку самого Telegram. |
| A username has 5 to 32 letters, digits or underscores and starts with a letter. | Ім’я користувача має від 5 до 32 латинських літер, цифр або підкреслень і починається з літери. |
| This account has too many active usernames. | У цього облікового запису забагато активних імен користувача. |
| Telegram does not take this name. | Telegram не приймає цього імені. |
| Telegram does not take this last name. | Telegram не приймає цього прізвища. |
| Telegram does not take this birthday. | Telegram не приймає цього дня народження. |
| Telegram allows this only to Premium accounts. | Telegram дозволяє це лише обліковим записам Premium. |
| This setting names too many people. | У цьому налаштуванні забагато людей. |
| This is not an e-mail address Telegram takes. | Це не та адреса пошти, яку приймає Telegram. |
| Telegram does not allow this e-mail address. | Telegram не дозволяє цієї адреси пошти. |
| The code has expired. Ask for a new one. | Термін дії коду минув. Попросіть новий. |
| The code is wrong or has expired. | Код неправильний або застарів. |
| The password is wrong. | Неправильний пароль. |
| The password has no recovery address. | Для пароля немає пошти для відновлення. |
| Telegram does not take this password. | Telegram не приймає цього пароля. |
| Telegram searches public posts by words for Premium accounts only. Search for a #hashtag. | Telegram шукає публічні дописи за словами лише для облікових записів Premium. Шукайте за #хештегом. |
| Telegram reads no voice messages for this account now: without Premium it has only a few free tries. | Telegram зараз не розпізнає голосових повідомлень для цього облікового запису: без Premium є лише кілька безкоштовних спроб. |
| Telegram could not read this recording. | Telegram не зміг прочитати цей запис. |
| Audio file | Аудіофайл |
| Location | Місце |
| Live location | Геопозиція наживо |
| Photo has expired | Час фото минув |
| Video has expired | Час відео минув |
| Video message has expired | Час відеоповідомлення минув |
| Voice message has expired | Час голосового повідомлення минув |
| Post | Допис |
| Long formatted post | Довгий оформлений допис |
| Paid photos or videos | Платні фото чи відео |
| Checklist | Список справ |
| Bill | Рахунок |
| Dice | Кубик |
| Interactive message | Інтерактивне повідомлення |
| Giveaway | Розіграш |
| Giveaway winners | Переможці розіграшу |
| A message this version of the app does not know | Повідомлення, якого ця версія програми не знає |
| Gift | Подарунок |
| Winners of the giveaway | Переможці розіграшу |
| The giveaway ended | Розіграш завершено |
| Costs | Коштує |
| Now | Зараз |
| For | Для чого |
| Prize | Приз |
| Refunded | Кошти повернено |
| Made into a collectible | Перетворено на колекційний |
| Model | Модель |
| Symbol | Символ |
| Backdrop | Тло |
| Winners | Переможців |
| Drawn | Розіграш |
| In | У |
| And in | І в |
| Those who join from now on | Тих, хто приєднається відтепер |
| Countries | Країни |
| Won by | Переміг |
| Not claimed | Не забрано |
| Price | Ціна |
| A test: no money is taken | Тест: гроші не знімаються |
| Paid | Оплачено |
| Somebody who stays unnamed | Хтось, хто лишається без імені |
| The group became a supergroup | Група стала супергрупою |
| The owner left the group | Власник виходить із групи |
| The group has a new owner | У групи новий власник |
| The video chat ended | Відеочат завершено |
| A payment was made | Платіж виконано |
| A payment was refunded | Платіж повернено |
| Something happened here that this app has no words for yet | Тут сталося щось, для чого ця програма ще не має слів |
| Someone you share a location with is near | Поруч людина, з якою ви ділитеся геопозицією |

## Said by the core: TikTok

| English | Ukrainian |
| --- | --- |
| TikTok logs in on its own page, or with a pasted session | У TikTok входять на його власній сторінці або зі вставленим сеансом |
| TikTok asks for codes on its own page | Коди TikTok питає на власній сторінці |
| Finding people on TikTok is not here yet: search in TikTok itself | Шукати людей у TikTok тут ще не можна: шукайте в самому TikTok |
| Following and blocking on TikTok are done in TikTok itself for now | Підписки й блокування в TikTok поки що роблять у самому TikTok |
| TikTok wants you to verify this account. Open TikTok and confirm it is you, then press Retry here | TikTok хоче, щоб ви підтвердили цей обліковий запис. Відкрийте TikTok, підтвердьте, що це ви, а тоді натисніть тут «Повторити» |
| TikTok has blocked this account from sending messages. Open TikTok to see why and for how long | TikTok заборонив цьому обліковому запису надсилати повідомлення. Відкрийте TikTok, щоб дізнатися, чому й на скільки |
| TikTok does not let this account write in this chat | TikTok не дозволяє цьому обліковому запису писати в цьому чаті |
| TikTok's filter refused it as against its Community Guidelines | Фільтр TikTok відхилив це як порушення правил спільноти |
| TikTok's filter hides it from the other person | Фільтр TikTok приховує це від іншої людини |
| TikTok logged this account out. Log in again under Accounts | TikTok завершив вхід цього облікового запису. Увійдіть знову в розділі «Облікові записи» |
| TikTok did not answer, so it may have arrived. Check before you press Retry | TikTok не відповів, тож воно могло надійти. Перевірте, перш ніж натиснути «Повторити» |
| TikTok gave an answer this app does not understand, so it may have arrived | TikTok дав відповідь, якої ця програма не розуміє, тож воно могло надійти |
| This chat is not in the inbox | Цього чату немає у вхідних |
| This message is not loaded | Це повідомлення не завантажено |
| This message is no longer waiting to be sent | Це повідомлення вже не чекає на надсилання |
| This chat is not a group | Цей чат не є групою |
| The double-tap heart can only be taken back in TikTok itself | Сердечко від подвійного натискання можна забрати лише в самому TikTok |
| TikTok has not got the message you reply to yet | TikTok ще не має повідомлення, на яке ви відповідаєте |
| TikTok deletes messages only for you, not for the other person | TikTok видаляє повідомлення лише для вас, а не для іншої людини |
| This message is not on TikTok yet | Цього повідомлення ще немає в TikTok |
| TikTok does not allow messages in this chat | TikTok не дозволяє повідомлень у цьому чаті |
| TikTok's filter refused the message | Фільтр TikTok відхилив повідомлення |
| TikTok's filter hides the message from the other person | Фільтр TikTok приховує повідомлення від іншої людини |
| Photos and files cannot be sent to TikTok from here yet. Send them in TikTok itself | Фото й файли звідси в TikTok ще не можна надіслати. Надішліть їх у самому TikTok |
| Write to them in TikTok itself first: a new chat cannot be started from here yet | Спершу напишіть цій людині в самому TikTok: почати новий чат звідси ще не можна |
| TikTok could not be reached. Try again | Не вдалося зв’язатися з TikTok. Спробуйте ще раз |
| TikTok wants you to verify this account. Open TikTok and confirm it is you, then try again | TikTok хоче, щоб ви підтвердили цей обліковий запис. Відкрийте TikTok, підтвердьте, що це ви, і спробуйте ще раз |
| TikTok answered something this app does not understand | TikTok відповів щось, чого ця програма не розуміє |
| TikTok account is not open | Обліковий запис TikTok не відкрито |
| Not a TikTok user | Це не користувач TikTok |
| TikTok has not said who this is | TikTok ще не сказав, хто це |
| Earlier message | Раніше повідомлення |
| Photo (open TikTok to see it) | Фото (відкрийте TikTok, щоб побачити) |
| Voice message (open TikTok to hear it) | Голосове повідомлення (відкрийте TikTok, щоб послухати) |
| Video (open TikTok to see it) | Відео (відкрийте TikTok, щоб побачити) |
| Sticker (open TikTok to see it) | Стікер (відкрийте TikTok, щоб побачити) |
| File (open TikTok to see it) | Файл (відкрийте TikTok, щоб побачити) |
| Shared a LIVE (open TikTok to see it) | LIVE (відкрийте TikTok, щоб побачити) |
| Shared a profile (open TikTok to see it) | Профіль (відкрийте TikTok, щоб побачити) |
| Shared a video (open TikTok to see it) | Поширене відео (відкрийте TikTok, щоб побачити) |
| Shared a story (open TikTok to see it) | Поширена історія (відкрийте TikTok, щоб побачити) |
| Message this app cannot show (open TikTok to see it) | Повідомлення, якого ця програма не показує (відкрийте TikTok, щоб побачити) |

## Said by the core: WhatsApp

| English | Ukrainian |
| --- | --- |
| Only a group has members | Учасники є лише в групі |
| Only a group's description can be changed here | Тут можна змінити лише опис групи |
| This invite has expired | Термін дії цього запрошення минув |
| This invite is broken | Це запрошення пошкоджене |
| Only words and polls can be posted in a WhatsApp channel from here | Звідси в канал WhatsApp можна дописувати лише текст і опитування |
| This channel is yours. Delete it on your phone. | Це ваш канал. Видаліть його на телефоні. |
| A channel needs a name | Каналу потрібна назва |
| WhatsApp has not taken this post yet; try again | WhatsApp ще не прийняв цей допис; спробуйте ще раз |
| This post cannot be changed here | Цей допис тут не можна змінити |
| This link leads to no channel. | Це посилання не веде до каналу. |
| A WhatsApp group is joined by its invite link | До групи WhatsApp приєднуються за посиланням-запрошенням |
| Only the community's admins can do this | Це можуть робити лише адміністратори спільноти |
| This group is in no community | Ця група не належить до жодної спільноти |
| WhatsApp changes only the name here | WhatsApp змінює тут лише ім’я |
| A name is needed | Потрібне ім’я |
| A username is chosen in WhatsApp on your phone | Ім’я користувача вибирають у WhatsApp на телефоні |
| An event starts later than now | Подія має початися пізніше, ніж зараз |
| An event ends after it starts | Подія має закінчитися після початку |
| This event cannot be answered here | На цю подію тут не можна відповісти |
| This event is over or was cancelled | Ця подія минула або її скасовано |
| WhatsApp logged this account out. Log in again under Accounts. | WhatsApp завершив вхід цього облікового запису. Увійдіть знову в розділі «Облікові записи». |
| WhatsApp edits only this account's messages | WhatsApp дає редагувати лише повідомлення цього облікового запису |
| WhatsApp edits only texts, and words under a file | WhatsApp дає редагувати лише текст і підписи до файлів |
| There is no such folder | Такої папки немає |
| WhatsApp has not told of its lists yet. Try again in a minute. | WhatsApp ще не показав своїх списків. Спробуйте за хвилину. |
| A WhatsApp list has chosen chats, not kinds of them | Список WhatsApp містить вибрані чати, а не їхні види |
| WhatsApp links a device with a QR code, or a code typed on the phone | WhatsApp зв’язує пристрій за QR-кодом або кодом, уведеним на телефоні |
| WhatsApp asks for no code or password here | WhatsApp не питає тут ні коду, ні пароля |
| WhatsApp has no closing a poll | У WhatsApp опитування не закривають |
| WhatsApp does not say where a message was forwarded from | WhatsApp не каже, звідки переслано повідомлення |
| WhatsApp empties a whole chat, and for you only | WhatsApp очищає лише весь чат і лише для вас |
| A WhatsApp group has no public name | Група WhatsApp не має публічної назви |
| The new group is not listed yet | Нової групи ще немає в списку |
| WhatsApp takes a JPEG photo | WhatsApp приймає фото JPEG |
| A WhatsApp picture is a photo | Зображення у WhatsApp — це фото |
| This pack's stickers are in a format only WhatsApp's own apps can show | Стікери цього набору мають формат, який показують лише програми WhatsApp |
| This sticker pack is too large | Цей набір стікерів завеликий |
| There is no such sticker pack | Такого набору стікерів немає |
| Enter the whole phone number, with the country's code | Введіть повний номер телефону з кодом країни |
| WhatsApp sent no code | WhatsApp не надіслав коду |
| WhatsApp has photos and videos to be seen once, no timer | У WhatsApp є фото й відео для одного перегляду, але немає таймера |
| A channel's posts are WhatsApp's to keep: they cannot be cleared | Дописи каналу зберігає WhatsApp: очистити їх не можна |
| WhatsApp mutes a channel for good or not at all | WhatsApp вимикає звук каналу назавжди або ніяк |
| This is nobody on WhatsApp | У WhatsApp такої людини немає |
| WhatsApp only blocks and unblocks here | WhatsApp тут лише блокує й розблоковує |
| WhatsApp gives no more pictures for a while | WhatsApp поки більше не дає зображень |
| WhatsApp has no polls that close by themselves here | У WhatsApp тут немає опитувань, що закриваються самі |
| WhatsApp shows who voted | WhatsApp показує, хто голосував |
| WhatsApp does not tell who voted in a channel | WhatsApp не каже, хто голосував у каналі |
| WhatsApp has no such setting | У WhatsApp немає такого налаштування |
| People are named for this on the phone only | Людей для цього вибирають лише на телефоні |
| WhatsApp does not have that choice | У WhatsApp немає такого варіанта |
| A quick reply needs a shortcut and a text | Швидкій відповіді потрібні скорочення й текст |
| A shortcut is one word | Скорочення — це одне слово |
| Another quick reply has this shortcut | Це скорочення має інша швидка відповідь |
| This quick reply is gone | Цієї швидкої відповіді вже немає |
| You were removed from this group: an admin has to add you again. | Вас вилучили з цієї групи: адміністратор має додати вас знову. |
| Only the group's admins can do this | Це можуть робити лише адміністратори групи |
| A WhatsApp group has admins and members only | У групі WhatsApp є лише адміністратори й учасники |
| WhatsApp gave no invite for them. Send them the group's invite link. | WhatsApp не дав запрошення для цієї людини. Надішліть їй посилання-запрошення групи. |
| A WhatsApp invite link has no end and no limit | Посилання-запрошення WhatsApp не має ні терміну, ні обмеження |
| They no longer ask to join | Ця людина більше не просить приєднатися |
| You are in this group already | Ви вже в цій групі |
| Only a WhatsApp group has this | Це є лише в групі WhatsApp |
| This number is not on WhatsApp. | Цього номера немає у WhatsApp. |
| WhatsApp has no stars for a channel's posts | У WhatsApp дописи каналу не позначають зіркою |
| Choose who sees the status | Виберіть, хто бачить статус |
| Nobody would see this status: choose who does | Цього статусу ніхто не побачив би: виберіть, хто бачить |
| The status is empty | Статус порожній |
| A status takes a JPEG or PNG photo, or an MP4 video | Для статусу потрібне фото JPEG чи PNG або відео MP4 |
| This status was put up on another device: delete it there | Цей статус опубліковано на іншому пристрої: видаліть його там |
| A status takes a photo or a video | Для статусу потрібне фото або відео |
| WhatsApp has 24 hours, 7 days and 90 days | У WhatsApp є 24 години, 7 днів і 90 днів |
| This works in WhatsApp on your phone only | Це працює лише у WhatsApp на телефоні |
| WhatsApp gave no link to this channel | WhatsApp не дав посилання на цей канал |
| Only an admin of both the group and the community can do this | Це може зробити лише той, хто є адміністратором і групи, і спільноти |
| WhatsApp keeps one profile picture: add a new one instead | WhatsApp зберігає одне фото профілю: натомість додайте нове |
| Only a group's picture can be changed here | Тут можна змінити лише зображення групи |
| WhatsApp is not connected | WhatsApp не під’єднано |
| WhatsApp account is not open | Обліковий запис WhatsApp не відкрито |
| WhatsApp account is not linked | Обліковий запис WhatsApp не зв’язано |
| Limit who sees your last seen first: online can then follow it. | Спершу обмежте, хто бачить час вашого відвідування: тоді статус «у мережі» може бути таким самим. |
| Everyone, or the same people as last seen. | Усі або ті самі люди, що й для часу відвідування. |
| Without them you do not see others' either. Groups always have them. | Без них ви теж не бачите чужих. У групах вони є завжди. |
| Calls from people you do not know can be silenced. | Дзвінки від незнайомих людей можна робити беззвучними. |
| But for some contacts, chosen on your phone. Another choice here ends that. | Крім деяких контактів, вибраних на телефоні. Інший вибір тут це скасує. |
| You are no longer in this group | Ви більше не в цій групі |
| Only admins can write here | Писати тут можуть лише адміністратори |
| They choose who may add them to groups. Send them an invite. | Ця людина сама вирішує, хто може додавати її до груп. Надішліть їй запрошення. |
| They left this group a short time ago. Send them the invite link. | Ця людина нещодавно вийшла з групи. Надішліть їй посилання-запрошення. |
| All my contacts | Усі мої контакти |
| Only the people I pick | Лише вибрані люди |
| WhatsApp did not keep that choice | WhatsApp не зберіг цього вибору |
| This channel takes no reactions. | Цей канал не приймає реакцій. |
| Event | Подія |
| Group invite | Запрошення до групи |
| View-once message | Повідомлення для одного перегляду |
| Cancelled | Скасовано |
| Ends | Закінчується |
| Going | Іду |
| Maybe | Можливо |
| Can't go | Не зможу |
| Sunday | Неділя |
| Monday | Понеділок |
| Tuesday | Вівторок |
| Wednesday | Середа |
| Thursday | Четвер |
| Friday | П’ятниця |
| Saturday | Субота |
| all day | цілодобово |
| by appointment | за попереднім записом |

## Said by the core: X

| English | Ukrainian |
| --- | --- |
| X did not confirm the message | X не підтвердив повідомлення |
| X deletes a conversation for you only | X видаляє розмову лише для вас |
| X has not shown this person here yet | X ще не показав тут цієї людини |
| X did not say who is in this group | X не сказав, хто в цій групі |
| X has not shown this account's profile here yet | X ще не показав тут профілю цього облікового запису |
| X has no such thing to do about someone | У X такої дії з людиною немає |
| X has ended this login. Log in again | X завершив цей вхід. Увійдіть знову |
| X wants you to do something on its page first | X хоче, щоб ви спершу щось зробили на його сторінці |
| X asks for fewer requests. Try again in a few minutes | X просить менше запитів. Спробуйте за кілька хвилин |
| X keeps this account's messages in X Chat only, which this app cannot use | X тримає повідомлення цього облікового запису лише в X Chat, яким ця програма користуватися не може |
| X does not let you write to this person | X не дозволяє вам писати цій людині |
| X took this for an automated request and refused it. Write in X itself for a while | X вирішив, що це автоматичний запит, і відхилив його. Пишіть якийсь час у самому X |
| X answered with another page | X відповів іншою сторінкою |
| X gave an answer this app cannot read | X дав відповідь, яку ця програма не може прочитати |
| X did not take the file | X не прийняв файл |
| X gave no address for this file | X не дав адреси цього файлу |
| X does not take messages in this conversation | X не приймає повідомлень у цій розмові |
| This conversation is in X Chat, which is encrypted. This app cannot write there: answer in X | Ця розмова в X Chat, а він зашифрований. Ця програма не може туди писати: відповідайте в X |

## Said by the core: The desktop app

| English | Ukrainian |
| --- | --- |
| Could not find the app's own program. | Не вдалося знайти саму програму. |
| Opening at login works on Linux only for now. | Відкриття під час входу поки працює лише в Linux. |
| Another chat is being saved. | Зберігається інший чат. |
| This network's chats cannot be saved. | Чати цієї мережі не можна зберегти. |
| Google's page did not open. Its login may have ended | Сторінка Google не відкрилася. Можливо, вхід у нього завершився |
| This link has no media to download. | За цим посиланням немає медіа для завантаження. |
| The app cannot open a login window. | Програма не може відкрити вікно входу. |
| There is nothing to play behind this link. | За цим посиланням немає що відтворювати. |
| This is too long to play here. | Це задовге, щоб відтворювати тут. |
| Folders can be chosen in the desktop app only. | Папки можна вибирати лише в програмі для комп’ютера. |
| This file is not here. | Цього файлу тут немає. |
| The Instagram login window was closed. | Вікно входу в Instagram закрито. |
| Could not find the Downloads folder. | Не вдалося знайти папку «Завантаження». |
| Could not save the file. | Не вдалося зберегти файл. |
| That is another account than the one to log in again. Use Add account for it. | Це інший обліковий запис, а не той, у який треба ввійти знову. Для нього скористайтеся «Додати обліковий запис». |
| The Messenger login window was closed. | Вікно входу в Messenger закрито. |
| The app's folder was not found. | Папку програми не знайдено. |
| The TikTok login window was closed. | Вікно входу в TikTok закрито. |
| Google did not take the address: it could not be reached, or gave no reason | Google не приймає адреси: він недоступний або не назвав причини |
| The login window was closed before the login was through. Try again | Вікно входу закрито, перш ніж вхід завершився. Спробуйте ще раз |

Below, `{…}` stands for a value. What follows a stroke in it says how the
value is written: `time` as "2 год", `people` as "вас" for "you".

## With values: Every network

| English | Ukrainian |
| --- | --- |
| The file is too big: at most {} MB here | Файл завеликий: тут щонайбільше {1} МБ |
| {what}: not supported here yet | {what\|told}: тут поки що не підтримується |
| {network} wants you to confirm something on its own site. This account is paused until that is done: nothing is sent or received. | {network} просить підтвердити щось на своєму сайті. Доки цього не зроблено, цей обліковий запис призупинено: нічого не надсилається й не надходить. |
| This account is paused: {network} wants you to confirm something on its own site. | Цей обліковий запис призупинено: {network} просить підтвердити щось на своєму сайті. |
| The kept messages cannot be opened: {error} | Не вдалося відкрити збережені повідомлення: {error\|told} |
| The kept messages cannot be read: {error} | Не вдалося прочитати збережені повідомлення: {error\|told} |
| Missing or expired: {}. Copy all cookies of {} while you are logged in there. | Немає або застаріло: {1}. Скопіюйте всі файли cookie сайту {2}, поки ви там увійшли. |
| {name} did not accept this session. It may have ended: log in to {name} in your browser and copy it again. | {name} не приймає цей сеанс. Можливо, він закінчився: увійдіть у {name} у своєму браузері та скопіюйте його знову. |
| No {} session was found in this. Paste the cookies as JSON, a Cookie header, or a request copied as cURL. | Тут не знайдено сеансу {1}. Вставте файли cookie як JSON, як заголовок Cookie або як запит, скопійований у форматі cURL. |
| Paste your {} session first. | Спершу вставте свій сеанс {1}. |
| This is another site's. Copy the cookies of {}. | Це від іншого сайту. Скопіюйте файли cookie сайту {1}. |
| This request carries no cookies. Copy one that {} answered while you were logged in. | У цьому запиті немає файлів cookie. Скопіюйте такий, на який {1} відповідає, поки ви увійшли. |
| {network} does not take this kind of file. | {network} не приймає файли такого типу. |
| {network} takes no files here. | {network} не приймає тут файлів. |
| {} takes no stickers here. | {1} не приймає тут стікерів. |
| This file is {}. {network} takes up to {}. | Розмір цього файлу — {1\|size}. {network} приймає щонайбільше {2\|size}. |
| The contacts could not be kept: {error} | Не вдалося зберегти контакти: {error\|told} |
| The contacts could not be read: {error} | Не вдалося прочитати контакти: {error\|told} |
| The contacts file is damaged: {error} | Файл контактів пошкоджено: {error\|told} |
| No connection can be made: {error} | Не вдалося встановити з’єднання: {error\|told} |
| Could not save the account: {error} | Не вдалося зберегти обліковий запис: {error\|told} |
| {} The app keeps trying. | {1\|told} Програма пробує далі. |
| Outgoing {call} | Вихідний {call\|told} |
| Outgoing {call}, {long} | Вихідний {call\|told}, {long\|time} |
| Incoming {call} | Вхідний {call\|told} |
| Incoming {call}, {long} | Вхідний {call\|told}, {long\|time} |

## With values: The desktop app

| English | Ukrainian |
| --- | --- |
| The bio is too long: {long} characters, and {limit} fit | Опис задовгий: {long\|characters}, а вміщається {limit} |
| Could not keep the reminder: {error} | Не вдалося зберегти нагадування: {error\|told} |
| Could not read the reminders: {error} | Не вдалося прочитати нагадування: {error\|told} |
| Could not keep the lock's setting: {error} | Не вдалося зберегти налаштування блокування: {error\|told} |
| Could not keep the setting: {error} | Не вдалося зберегти налаштування: {error\|told} |
| Could not turn off opening at login: {error} | Не вдалося вимкнути запуск під час входу в систему: {error\|told} |
| Could not turn on opening at login: {error} | Не вдалося увімкнути запуск під час входу в систему: {error\|told} |
| The chat could not be saved: {error} | Не вдалося зберегти чат: {error\|told} |
| Could not save the file: {error} | Не вдалося зберегти файл: {error\|told} |

## With values: Discord

| English | Ukrainian |
| --- | --- |
| A name on Discord has at most {NAME_LENGTH} characters | Ім’я в Discord має щонайбільше {NAME_LENGTH\|characters} |
| Discord takes a status of at most {STATUS_LENGTH} characters | Статус у Discord має щонайбільше {STATUS_LENGTH\|characters} |
| Discord takes {NOTE_LENGTH} characters in a note | Нотатка в Discord має щонайбільше {NOTE_LENGTH\|characters} |
| Give it a name of at most {CHANNEL_NAME} characters | Дайте назву, у якій щонайбільше {CHANNEL_NAME\|characters} |
| Give it a name of at most {NAME_LENGTH} characters | Дайте назву, у якій щонайбільше {NAME_LENGTH\|characters} |
| Give the server a name of {} to {} characters | Дайте серверу назву: щонайменше {1}, щонайбільше {2\|characters} |
| An option has at most {ANSWER_MAX} characters | Варіант має щонайбільше {ANSWER_MAX\|characters} |
| A poll has 2 to {ANSWERS_MAX} options | Опитування має щонайменше 2, щонайбільше {ANSWERS_MAX\|options} |
| A poll's question has 1 to {QUESTION_MAX} characters | Запитання має щонайменше 1, щонайбільше {QUESTION_MAX\|characters} |
| Not sent yet: {} is not your friend on Discord and you have never written to each other. Discord limits accounts that message strangers. Send it again to go ahead. | Ще не надіслано: {1} не серед ваших друзів у Discord, і ви ніколи не листувалися. Discord обмежує облікові записи, які пишуть незнайомцям. Щоб усе ж надіслати, надішліть ще раз. |
| Discord refused this connection. A VPN or the network you are on can be the reason. Try again in {}. | Discord відхиляє це з’єднання. Причиною може бути VPN або мережа, у якій ви зараз. Спробуйте ще раз через {1\|time}. |
| Discord cannot be reached: {0} | Немає зв’язку з Discord: {0\|told} |
| Discord rejected authentication: {0} | Discord не приймає вхід: {0\|told} |
| Invalid input: {0} | Неправильні дані: {0\|told} |
| Media error: {0} | Помилка з медіафайлом: {0\|told} |
| Session storage error: {0} | Не вдалося зберегти або прочитати сеанс: {0\|told} |
| Discord API error (HTTP {status}, code {code:?}): {message} | Помилка Discord (HTTP {status}, код {code}): {message\|told} |
| {} also needs {} | Для {1} потрібно ще {2} |
| {} does not know “{}” | {1} не знає «{2}» |
| “{name}” wants {wants} | Для «{name}» потрібно: {wants\|told} |
| one of these: {} | одне з цього: {1} |
| {} takes nothing more | {1} більше нічого не приймає |
| The bot asks to fill in the form “{title}”, which works only in Discord's own app | Бот просить заповнити форму «{title}», а це працює лише в самій програмі Discord |
| Competing in {name} | Змагається: {name} |
| Listening to {name} | Слухає: {name} |
| Playing {name} | Грає: {name} |
| Streaming {name} | Транслює: {name} |
| Watching {name} | Дивиться: {name} |
| The poll “{question}” ended: “{winner}”, {} of {} votes | Опитування «{question}» завершено: «{winner}», голосів {1} з {2} |
| The poll “{question}” ended without a winner | Опитування «{question}» завершено без переможця |
| The thread is on {name}’s “{}” | Ця гілка — до повідомлення «{1}», автор: {name} |

## With values: Google Chat

| English | Ukrainian |
| --- | --- |
| Google Chat did not open its channel ({}) | Google Chat не відкриває свій канал ({1}) |
| Google Chat's channel answered with an error ({status}) | Канал Google Chat повертає помилку ({status}) |
| Google Chat answered with an error ({}) | Google Chat повертає помилку ({1}) |
| Google Chat could not be reached: {error} | Немає зв’язку з Google Chat: {error\|told} |

## With values: Google Messages

| English | Ukrainian |
| --- | --- |
| You left the group, but it is not deleted: {error} | Ви вийшли з групи, але її не видалено: {error\|told} |
| The pairing key is not usable: {error} | Ключ сполучення непридатний: {error\|told} |
| Google did not take the address (code {code}) | Google не приймає адреси (код {code}) |
| Google refused this (code {code}), though this device is still paired. Nothing was sent. Try again in a few minutes | Google відхиляє цю дію (код {code}), хоча цей пристрій і далі в парі з телефоном. Нічого не надіслано. Спробуйте ще раз за кілька хвилин |
| Your phone did not pair (code {other}). Try again | Не вдалося створити пару з телефоном (код {other}). Спробуйте ще раз |
| {} has no end-to-end encryption, and the group would lose it. Add them on your phone if you want that | {1} не має наскрізного шифрування, і група його втратить. Якщо ви цього хочете, додайте цю людину з телефона |
| {} has no RCS, so they cannot be in this group | {1} не має RCS, тож не може бути в цій групі |
| Your phone says: {words} | Телефон повідомляє: {words\|told} |
| Google Messages could not be reached: {error} | Немає зв’язку з Google Messages: {error\|told} |

## With values: Instagram

| English | Ukrainian |
| --- | --- |
| Instagram could not translate this message ({}) | Instagram не може перекласти це повідомлення ({1}) |
| Instagram is not connected yet: {problem} | Instagram ще не під’єднано: {problem\|told} |
| Instagram has no user {user} | В Instagram немає користувача {user} |
| Instagram did not take the push address ({}) | Instagram не приймає адресу для сповіщень ({1}) |
| A note has at most {LONGEST} characters | Нотатка має щонайбільше {LONGEST\|characters} |

## With values: LinkedIn

| English | Ukrainian |
| --- | --- |
| LinkedIn could not be reached: {error} | Немає зв’язку з LinkedIn: {error\|told} |
| LinkedIn refused this ({status}) | LinkedIn відхиляє цю дію ({status}) |
| LinkedIn refused this ({status}, {code}) | LinkedIn відхиляє цю дію ({status}, {code}) |

## With values: Media behind a link

| English | Ukrainian |
| --- | --- |
| {site}: needs a signed-in account: {reason} | {site}: потрібно ввійти в обліковий запис: {reason\|told} |
| {site}: not available: {reason} | {site}: недоступно: {reason\|told} |
| {site}: unexpected response (the site may have changed): {detail} | {site}: неочікувана відповідь (можливо, сайт змінився): {detail} |
| not a supported media link: {0} | це посилання не підтримується: {0} |

## With values: Messenger

| English | Ukrainian |
| --- | --- |
| Only {0} PIN attempts are left, so the PIN was not sent. Use the recovery code, or reset the PIN in Messenger on a phone that has these chats. | Спроб ввести PIN-код лишилося: {0}, тож його не надіслано. Скористайтеся кодом відновлення або скиньте PIN-код у Messenger на телефоні, де є ці чати. |
| That PIN is wrong. {left} attempts are left. | Неправильний PIN-код. Спроб лишилося: {left}. |
| Messenger refused the message: {error} | Messenger відхиляє повідомлення: {error\|told} |
| Messenger did not take the push address ({}). | Messenger не приймає адресу для сповіщень ({1}). |
| Facebook logged you in, but your chats could not be loaded. {} Log in again to retry. | Вхід у Facebook виконано, але не вдалося завантажити чати. {1\|told} Щоб спробувати ще раз, увійдіть знову. |

## With values: Signal

| English | Ukrainian |
| --- | --- |
| Signal could not start: {error} | Не вдалося запустити Signal: {error\|told} |
| Signal did not link this device: {service} | Signal не прив’язує цей пристрій: {service\|told} |
| The file could not be sent: {error} | Не вдалося надіслати файл: {error\|told} |
| Your safety number with {name} changed: they may have a new phone | Ваш код безпеки з {name} змінився: можливо, у цієї людини новий телефон |
| Signal did not answer: {error} | Signal не відповідає: {error\|told} |
| Signal did not change the group: {error} | Signal не змінює групу: {error\|told} |
| Signal did not answer for a member: {error} | Signal не відповідає щодо учасника: {error\|told} |
| The group cannot be read: {error} | Не вдалося прочитати дані групи: {error\|told} |
| The group cannot be changed: {error} | Не вдалося змінити групу: {error\|told} |
| Signal did not take the profile: {error} | Signal не приймає профіль: {error\|told} |
| {what} has {most} characters at most on Signal | {what\|told}: у Signal щонайбільше {most\|characters} |
| Signal answered {status} | Signal відповідає {status} |
| What your phone shares cannot be reached: {error} | Немає доступу до того, чим ділиться ваш телефон: {error\|told} |
| Declined {} | Відхилений {1\|told} |

## With values: Slack

| English | Ukrainian |
| --- | --- |
| Slack answered with an error ({}) | Slack повертає помилку ({1}) |
| Slack answered with an error ({code}) | Slack повертає помилку ({code}) |
| Slack could not be reached: {error} | Немає зв’язку зі Slack: {error\|told} |

## With values: Telegram

| English | Ukrainian |
| --- | --- |
| Telegram wants a pause. Try again in {}. | Telegram просить зробити паузу. Спробуйте ще раз через {1\|time}. |
| The password was set only lately. Telegram allows this in {}. | Пароль установлено зовсім недавно. Telegram дозволить це через {1\|time}. |
| This app logged in only lately. Telegram allows this in {}. | Ця програма ввійшла зовсім недавно. Telegram дозволить це через {1\|time}. |
| Checklist: {} | Список справ: {1} |
| The bot asks for {what}, which this app cannot give it | Бот просить те, чого ця програма не може йому дати: {what\|told} |
| {} to unlock. {NOT_PAID_HERE}. | Щоб відкрити: {1\|count}. {NOT_PAID_HERE\|told}. |
| Turned into {} | Обміняно на {1\|count} |
| {winners} × Telegram Premium for {} | {winners} × Telegram Premium: {1\|time} |
| Username @{name} not found. | Ім’я користувача @{name} не знайдено. |
| A name has at most {NAME_LIMIT} characters. | Ім’я має щонайбільше {NAME_LIMIT\|characters}. |
| An option is longer than {OPTION_MAX} characters | Варіант задовгий: дозволено щонайбільше {OPTION_MAX\|characters} |
| A poll has at most {OPTIONS_MAX} options | Опитування має щонайбільше {OPTIONS_MAX\|options} |
| Telegram closes a poll after {} minutes at most | Telegram закриває опитування щонайпізніше через {1} хв |
| The explanation is longer than {EXPLANATION_MAX} characters | Пояснення задовге: дозволено щонайбільше {EXPLANATION_MAX\|characters} |
| The question is longer than {QUESTION_MAX} characters | Запитання задовге: дозволено щонайбільше {QUESTION_MAX\|characters} |
| Also set in Telegram's own app, and kept: {}. | Також задано в самій програмі Telegram, і це збережено: {1\|list}. |
| not allowed: {} | не дозволено: {1\|told} |
| the members of {count} groups | учасники груп ({count}) |
| Today's free searches of public posts are used up. Search again {when}, or for a #hashtag. | Безкоштовні пошуки публічних дописів на сьогодні вичерпано. Шукайте знову {when\|told} або шукайте #хештег. |
| in {hours} hours | через {hours} год |
| allowed: {} | дозволено: {1\|told} |

## With values: TikTok

| English | Ukrainian |
| --- | --- |
| TikTok refused this (code {code}) | TikTok відхиляє цю дію (код {code}) |
| TikTok refused it (code {code}) | TikTok відхиляє це (код {code}) |
| TikTok refused ({code}): {message} | TikTok відхиляє це ({code}): {message\|told} |
| TikTok asks to verify the login: {e} | TikTok просить підтвердити вхід: {e\|told} |
| unexpected answer from TikTok: {e} | неочікувана відповідь TikTok: {e\|told} |
| Not found: {what} | Не знайдено: {what\|told} |
| TikTok user {:04} | Користувач TikTok {1} |

## With values: WhatsApp

| English | Ukrainian |
| --- | --- |
| Asked to join {name}: an admin has to let you in | Запит на вступ надіслано: {name}. Вас має прийняти адміністратор |
| Group invite: {name} | Запрошення до групи: {name} |
| This app makes no calls. The number is {number} | Ця програма не телефонує. Номер: {number} |
| You joined {name} | Ви приєдналися: {name} |
| The channel did not take the reaction (error {code}) | Канал не приймає реакцію (помилка {code}) |
| The channel did not take the vote (error {code}) | Канал не приймає голос (помилка {code}) |
| This channel takes only these reactions: {} | Цей канал приймає лише такі реакції: {1} |
| The community was made, but without its description: {error} | Спільноту створено, але без опису: {error\|told} |
| WhatsApp refused it for this group: {code} | WhatsApp відхиляє це для цієї групи: {code} |
| A name has at most {NAME_MAX} characters | Ім’я має щонайбільше {NAME_MAX\|characters} |
| An event's description has at most {ABOUT_MAX} characters | Опис події має щонайбільше {ABOUT_MAX\|characters} |
| An event's name has 1 to {TITLE_MAX} characters | Назва події має щонайменше 1, щонайбільше {TITLE_MAX\|characters} |
| Event: {name} | Подія: {name} |
| WhatsApp refused the message (error {code}) | WhatsApp відхиляє повідомлення (помилка {code}) |
| No sign of the phone with this WhatsApp account for {days} days. Open WhatsApp on it: after 14 days without it, WhatsApp logs linked devices out. | Телефон із цим обліковим записом WhatsApp не з’являвся {days\|days}. Відкрийте на ньому WhatsApp: після 14 днів без телефона WhatsApp виводить з облікового запису прив’язані пристрої. |
| WhatsApp banned this account until {end}. | WhatsApp блокує цей обліковий запис до {end\|date}. |
| WhatsApp restricted this account until {end}: it can’t start new chats. Chats you already have still work. | WhatsApp обмежує цей обліковий запис до {end\|date}: не можна починати нові чати. Наявні чати працюють і далі. |
| WhatsApp restricted this account until {end}: linked devices can’t send. Use your phone until then. | WhatsApp обмежує цей обліковий запис до {end\|date}: прив’язані пристрої не можуть надсилати. До того часу користуйтеся телефоном. |
| Sticker pack “{name}” | Набір стікерів «{name}» |
| They are found only with their key: write "@{name} 1234", with their numbers | Цю людину можна знайти лише з її ключем: напишіть «@{name} 1234» з її цифрами |
| the picture did not come ({}) | зображення не надійшло ({1}) |
| an option has at most {OPTION_MAX} characters | варіант має щонайбільше {OPTION_MAX\|characters} |
| a poll has 2 to {OPTIONS_MAX} options | опитування має щонайменше 2, щонайбільше {OPTIONS_MAX\|options} |
| a poll's question has 1 to {QUESTION_MAX} characters | запитання має щонайменше 1, щонайбільше {QUESTION_MAX\|characters} |
| WhatsApp gave no code for this number. Check it, or use the QR code. ({}) | WhatsApp не дає коду для цього номера. Перевірте номер або скористайтеся QR-кодом. ({1}) |
| Time in {} | Час: {1} |
| My contacts except {}, as set on the phone | Мої контакти, крім вибраних ({1\|number}), як задано на телефоні |
| Only {}, as set on the phone | Лише вибрані ({1\|number}), як задано на телефоні |
| WhatsApp takes only {LIKE} on a status | На статус WhatsApp приймає лише {LIKE} |

## With values: X

| English | Ukrainian |
| --- | --- |
| X could not be reached: {error} | Немає зв’язку з X: {error\|told} |
| X refused this ({status}) | X відхиляє цю дію ({status}) |
| X refused this ({status}, reason {code}) | X відхиляє цю дію ({status}, причина {code}) |

## Grey lines, after "Ви" / after a name: Every network

| English | Ukrainian |
| --- | --- |
| joined | приєдналися / приєднується |
| left | вийшли / виходить |
| added {} | додали {1\|people} / додає {1\|people} |
| removed {} | вилучили {1\|people} / вилучає {1\|people} |
| created the group | створили групу / створює групу |
| created “{title}” | створили «{title}» / створює «{title}» |
| changed the name to “{title}” | змінили назву на «{title}» / змінює назву на «{title}» |
| changed the photo | змінили фото / змінює фото |
| removed the photo | прибрали фото / прибирає фото |
| pinned a message | закріпили повідомлення / закріплює повідомлення |
| turned off disappearing messages | вимкнули зникомі повідомлення / вимикає зникомі повідомлення |
| set messages to disappear after {} | увімкнули зникомі повідомлення: {1\|time} / вмикає зникомі повідомлення: {1\|time} |

## Grey lines, after "Ви" / after a name: Discord

| English | Ukrainian |
| --- | --- |
| started a call | почали дзвінок / починає дзвінок |
| boosted the server | підтримали сервер бустом / підтримує сервер бустом |
| boosted the server {times} times | підтримали сервер бустами ({times}) / підтримує сервер бустами ({times}) |
| boosted the server: it is now at level 1 | підтримали сервер бустом: тепер у нього рівень 1 / підтримує сервер бустом: тепер у нього рівень 1 |
| boosted the server: it is now at level 2 | підтримали сервер бустом: тепер у нього рівень 2 / підтримує сервер бустом: тепер у нього рівень 2 |
| boosted the server: it is now at level 3 | підтримали сервер бустом: тепер у нього рівень 3 / підтримує сервер бустом: тепер у нього рівень 3 |
| followed “{content}”: its news come to this channel | підписалися на «{content}»: новини надходитимуть у цей канал / підписується на «{content}»: новини надходитимуть у цей канал |
| started the thread “{content}” | почали гілку «{content}» / починає гілку «{content}» |
| wrote something the server’s AutoMod stopped | написали те, що зупиняє AutoMod сервера / пише те, що зупиняє AutoMod сервера |
| subscribed to “{name}” | оформили підписку «{name}» / оформлює підписку «{name}» |
| subscribed to a role | оформили підписку на роль / оформлює підписку на роль |
| started the stage “{content}” | почали трибуну «{content}» / починає трибуну «{content}» |
| ended the stage “{content}” | завершили трибуну «{content}» / завершує трибуну «{content}» |
| is now a speaker | тепер серед доповідачів / тепер серед доповідачів |
| changed the stage’s topic to “{content}” | змінили тему трибуни на «{content}» / змінює тему трибуни на «{content}» |
| upgraded an app of the server | оформили платну версію застосунку сервера / оформлює платну версію застосунку сервера |
| paused invites or DMs in the server | призупинили запрошення або особисті повідомлення на сервері / призупиняє запрошення або особисті повідомлення на сервері |
| let invites and DMs work again in the server | відновили запрошення й особисті повідомлення на сервері / відновлює запрошення й особисті повідомлення на сервері |
| reported a raid on the server | повідомили про рейд на сервер / повідомляє про рейд на сервер |
| said that the raid on the server was none | повідомили, що рейду на сервер не було / повідомляє, що рейду на сервер не було |
| bought something in the server’s shop | купили щось у магазині сервера / купує щось у магазині сервера |

## Grey lines, after "Ви" / after a name: Signal

| English | Ukrainian |
| --- | --- |
| let only admins write | дозволили писати лише адміністраторам / дозволяє писати лише адміністраторам |
| let everyone write | дозволили писати всім / дозволяє писати всім |
| made {name} an admin | зробили адміністратором {name\|people} / робить адміністратором {name\|people} |
| made {name} no longer an admin | забрали права адміністратора: {name\|names} / забирає права адміністратора: {name\|names} |
| ended the poll “{}” | завершили опитування «{1}» / завершує опитування «{1}» |
| changed the group's description | змінили опис групи / змінює опис групи |
| removed the group's description | прибрали опис групи / прибирає опис групи |
| invited {who} | запросили {who\|people} / запрошує {who\|people} |
| declined the invitation | відхилили запрошення / відхиляє запрошення |
| took back an invitation | відкликали запрошення / відкликає запрошення |
| asked to join | попросилися до групи / проситься до групи |
| no longer asks to join | більше не проситеся до групи / більше не проситься до групи |
| turned down {who}, who asked to join | відхилили запит на вступ: {who\|names} / відхиляє запит на вступ: {who\|names} |
| let {who} change what the group is called | дозволили змінювати дані групи: {who\|told} / дозволяє змінювати дані групи: {who\|told} |
| let {} add people | дозволили додавати людей: {1\|told} / дозволяє додавати людей: {1\|told} |
| turned on the group's link | увімкнули посилання на групу / вмикає посилання на групу |
| turned on the group's link, with admins' approval | увімкнули посилання на групу зі схваленням адміністраторів / вмикає посилання на групу зі схваленням адміністраторів |
| turned off the group's link | вимкнули посилання на групу / вимикає посилання на групу |
| made a new link for the group | створили нове посилання на групу / створює нове посилання на групу |
| ended the group | закрили групу назавжди / закриває групу назавжди |

## Grey lines, after "Ви" / after a name: Telegram

| English | Ukrainian |
| --- | --- |
| joined Telegram | приєдналися до Telegram / тепер у Telegram |
| changed the wallpaper | змінили шпалери / змінює шпалери |
| changed the chat's theme | змінили тему чату / змінює тему чату |
| turned off saving and forwarding here | заборонили зберігати й пересилати звідси / забороняє зберігати й пересилати звідси |
| allowed saving and forwarding here | дозволили зберігати й пересилати звідси / дозволяє зберігати й пересилати звідси |
| boosted the group {} | підтримали групу бустом {1\|count} / підтримує групу бустом {1\|count} |
| created the topic “{}” | створили тему «{1}» / створює тему «{1}» |
| changed the topic's icon | змінили значок теми / змінює значок теми |
| changed the topic's name to “{}” | змінили назву теми на «{1}» / змінює назву теми на «{1}» |
| closed the topic | закрили тему / закриває тему |
| reopened the topic | знову відкрили тему / знову відкриває тему |
| hid the topic | приховали тему / приховує тему |
| showed the topic again | знову показали тему / знову показує тему |
| started a group call | почали груповий дзвінок / починає груповий дзвінок |
| scheduled a video chat | запланували відеочат / планує відеочат |
| started a video chat | почали відеочат / починає відеочат |
| invited people to the video chat | запросили людей у відеочат / запрошує людей у відеочат |
| took a screenshot | зробили знімок екрана / робить знімок екрана |
| scored {} | набрали очок: {1} / набирає очок: {1} |
| added “{}” to the poll | додали «{1}» до опитування / додає «{1}» до опитування |
| removed “{}” from the poll | прибрали «{1}» з опитування / прибирає «{1}» з опитування |
| ticked tasks in the checklist | позначили завдання у списку / позначає завдання у списку |
| added tasks to the checklist | додали завдання до списку / додає завдання до списку |
| suggested a profile photo | запропонували фото профілю / пропонує фото профілю |
| suggested adding a birthday | запропонували додати день народження / пропонує додати день народження |
| sent a gift | надіслали подарунок / надсилає подарунок |
| gave Telegram Premium as a gift | подарували Telegram Premium / дарує Telegram Premium |
| gave Telegram Stars as a gift | подарували Telegram Stars / дарує Telegram Stars |
| started a giveaway | почали розіграш / починає розіграш |

## Grey lines, after "Ви" / after a name: WhatsApp

| English | Ukrainian |
| --- | --- |
| made {} an admin | зробили адміністратором {1\|people} / робить адміністратором {1\|people} |
| made {} no longer an admin | забрали права адміністратора: {1\|names} / забирає права адміністратора: {1\|names} |
| changed the group description | змінили опис групи / змінює опис групи |
| removed the group description | прибрали опис групи / прибирає опис групи |
| let only admins change the group | дозволили змінювати групу лише адміністраторам / дозволяє змінювати групу лише адміністраторам |
| let everyone change the group | дозволили змінювати групу всім / дозволяє змінювати групу всім |
| let admins approve who joins | увімкнули схвалення нових учасників / вмикає схвалення нових учасників |
| let people join without approval | вимкнули схвалення нових учасників / вимикає схвалення нових учасників |
| reset the invite link | скинули посилання-запрошення / скидає посилання-запрошення |
| put this group into a community | додали цю групу до спільноти / додає цю групу до спільноти |
| took this group out of its community | вилучили цю групу зі спільноти / вилучає цю групу зі спільноти |

## What admins did: Telegram

| English | Ukrainian |
| --- | --- |
| edited a message | редагує повідомлення |
| deleted a message | видаляє повідомлення |
| pinned a message | закріплює повідомлення |
| unpinned a message | відкріплює повідомлення |
| ended a poll | завершує опитування |
| joined | приєднується |
| joined by an invite link | приєднується за посиланням-запрошенням |
| was let in | проходить схвалення і приєднується |
| added {} | додає {1\|people} |
| left | виходить |
| made {} the owner | робить власником {1\|people} |
| changed what {} may do as an admin | змінює права адміністратора: {1\|names} |
| made {} an admin | робить адміністратором {1\|people} |
| took {}'s admin rights | забирає права адміністратора: {1\|names} |
| banned {} | блокує {1\|people} |
| restricted {} | обмежує {1\|people} |
| took {} off the banned | розблоковує {1\|people} |
| lifted {}'s restrictions | знімає обмеження: {1\|names} |
| removed {} | вилучає {1\|people} |
| changed what {} may do | змінює дозволи: {1\|names} |
| removed {}'s tag | прибирає позначку: {1\|names} |
| changed {{}}'s tag to “{}” | змінює позначку на «{2}»: {1\|names} |
| changed the reactions | змінює реакції |
| changed the description | змінює опис |
| changed the linked chat | змінює пов’язаний чат |
| turned auto-delete off | вимикає автовидалення |
| set messages to go after {} | вмикає автовидалення повідомлень: {1\|time} |
| changed what members may do | змінює дозволи учасників |
| removed the photo | прибирає фото |
| changed the photo | змінює фото |
| turned slow mode off | вимикає повільний режим |
| set slow mode to {} | вмикає повільний режим: {1\|time} |
| changed the name to “{}” | змінює назву на «{1}» |
| changed the public link | змінює публічне посилання |
| turned on {what} | вмикає {what\|told} |
| turned off {what} | вимикає {what\|told} |
| changed an invite link | змінює посилання-запрошення |
| ended an invite link | скасовує посилання-запрошення |
| deleted an invite link | видаляє посилання-запрошення |
| started a video chat | починає відеочат |
| ended the video chat | завершує відеочат |
| made the topic “{}” | створює тему «{1}» |
| changed the topic “{}” | змінює тему «{1}» |
| closed the topic “{}” | закриває тему «{1}» |
| opened the topic “{}” | відкриває тему «{1}» |
| deleted the topic “{}” | видаляє тему «{1}» |
| changed the pinned topics | змінює закріплені теми |
| changed the settings | змінює налаштування |

## What admins did: Discord

| English | Ukrainian |
| --- | --- |
| changed the server's settings | змінює налаштування сервера |
| made {} | створює {1\|channel} |
| renamed #{} to #{} | перейменовує #{1} на #{2} |
| turned slow mode off in {} | вимикає повільний режим у {1\|channel} |
| set slow mode of {seconds} seconds in {} | вмикає повільний режим ({seconds} с) у {1\|channel} |
| changed {} | змінює {1\|channel} |
| deleted {} | видаляє {1\|channel} |
| changed who may do what in {} | змінює права в {1\|channel} |
| removed those who had been away | вилучає тих, хто давно не заходить |
| removed {count} who had been away | вилучає тих, хто давно не заходить ({count}) |
| lifted the ban on {} | розблоковує {1\|people} |
| silenced {} for a time | тимчасово забороняє писати: {1\|names} |
| let {} write again | знову дозволяє писати: {1\|names} |
| changed their name here | змінює своє ім’я тут |
| changed the name of {} here | змінює ім’я тут: {1\|names} |
| gave {} the role {given} | надає роль {given\|quoted}: {1\|names} |
| took the role {taken} from {} | забирає роль {taken\|quoted}: {1\|names} |
| gave {} the role {given} for {taken} | надає роль {given\|quoted} замість {taken\|quoted}: {1\|names} |
| changed the roles of {} | змінює ролі: {1\|names} |
| moved {} to {} | переміщує людей ({1\|number}) у {2\|channel} |
| ended the call for {} | завершує дзвінок для інших ({1\|number}) |
| added the bot {} | додає бота {1\|people} |
| made the role{} | створює роль{1\|quoted} |
| changed the role{} | змінює роль{1\|quoted} |
| deleted the role{} | видаляє роль{1\|quoted} |
| made an invite | створює запрошення |
| changed an invite | змінює запрошення |
| ended an invite | скасовує запрошення |
| made the webhook{} | створює вебхук{1\|quoted} |
| changed the webhook{} | змінює вебхук{1\|quoted} |
| deleted the webhook{} | видаляє вебхук{1\|quoted} |
| added the emoji{} | додає емодзі{1\|quoted} |
| renamed the emoji{} | перейменовує емодзі{1\|quoted} |
| deleted the emoji{} | видаляє емодзі{1\|quoted} |
| deleted {} of {} in {} | видаляє повідомлення ({1\|number}) у {3\|channel}, автор: {2\|names} |
| deleted {} in {} | видаляє повідомлення ({1\|number}) у {2\|channel} |
| pinned a message of {} in {} | закріплює повідомлення в {2\|channel}, автор: {1\|names} |
| unpinned a message of {} in {} | відкріплює повідомлення в {2\|channel}, автор: {1\|names} |
| added an integration | додає інтеграцію |
| changed an integration | змінює інтеграцію |
| removed an integration | прибирає інтеграцію |
| opened a stage | відкриває трибуну |
| changed a stage | змінює трибуну |
| closed a stage | закриває трибуну |
| added the sticker{} | додає стікер{1\|quoted} |
| changed the sticker{} | змінює стікер{1\|quoted} |
| deleted the sticker{} | видаляє стікер{1\|quoted} |
| planned the event{} | планує подію{1\|quoted} |
| changed the event{} | змінює подію{1\|quoted} |
| called off the event{} | скасовує подію{1\|quoted} |
| started the thread {} | починає гілку {1\|channel} |
| changed the thread {} | змінює гілку {1\|channel} |
| deleted the thread {} | видаляє гілку {1\|channel} |
| changed who may use a bot's commands | змінює, хто може користуватися командами бота |
| added the sound{} | додає звук{1\|quoted} |
| changed the sound{} | змінює звук{1\|quoted} |
| deleted the sound{} | видаляє звук{1\|quoted} |
| made the AutoMod rule{} | створює правило AutoMod{1\|quoted} |
| changed the AutoMod rule{} | змінює правило AutoMod{1\|quoted} |
| deleted the AutoMod rule{} | видаляє правило AutoMod{1\|quoted} |
| (AutoMod) had a message held back in {} | (AutoMod): повідомлення затримано в {1\|channel} |
| (AutoMod) had a message reported in {} | (AutoMod): на повідомлення поскаржено в {1\|channel} |
| was silenced by AutoMod for a time | тимчасово не може писати через AutoMod |
| was put aside by AutoMod | під карантином AutoMod |
| changed what newcomers are asked | змінює запитання для новачків |
| changed the server's guide | змінює путівник сервера |
| changed the status of {} | змінює статус {1\|channel} |
| changed what newcomers have to accept | змінює умови для новачків |
| changed the server's profile | змінює профіль сервера |
| changed something this app has no words for | змінює щось, для чого ця програма не має слів |

## Parts of those sentences

| English | Ukrainian |
| --- | --- |
| someone | хтось |
| a poll | опитування |
| people | люди |
| a chat | чат |
| a bot | бот |
| later | пізніше |
| in an hour | через годину |
| topics | теми |
| signatures | підписи |
| the protection of content | захист вмісту |
| only admins | лише адміністратори |
| every member | усі учасники |
| a channel | каналі |
| a whole number | ціле число |
| yes or no | yes або no |
| a person, as @name | людина, як @name |
| a channel, which works only in Discord's own app | канал, а це працює лише в самій програмі Discord |
| a role, which works only in Discord's own app | роль, а це працює лише в самій програмі Discord |
| a number | число |
| a file, which works only in Discord's own app | файл, а це працює лише в самій програмі Discord |
| the members of 1 group | учасники 1 групи |
| allowed: bots | дозволено: боти |
| not allowed: bots | не дозволено: боти |
| allowed: Premium accounts | дозволено: облікові записи з Premium |
| not allowed: contacts | не дозволено: контакти |
| one more rule | ще одне правило |
| call | дзвінок |
| video call | відеодзвінок |
| characters | {count} символ / {count} символи / {count} символів / {count} символу |
| options | {count} варіант / {count} варіанти / {count} варіантів / {count} варіанта |
| days | {count} день / {count} дні / {count} днів / {count} дня |
| Star | {count} зірка / {count} зірки / {count} зірок |
| time | {count} раз / {count} рази / {count} разів / {count} раза |
| You | Ви |
| Someone | Хтось |
| you##whom | вас |
| someone##whom | когось |
| several##whom | кількох людей |
| you | ви |
| someone | хтось |
| several | кілька людей |
| and | {first} і {last} |
| more | {first} та ще {count} |

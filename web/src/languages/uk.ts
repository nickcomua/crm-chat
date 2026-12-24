/**
 * Ukrainian. Written by a machine: a speaker has to read it before it is
 * called good (docs/plans/languages.md).
 */
import type { Words } from '../words'

export const words: Words = {
  // What many places say.
  Cancel: 'Скасувати',
  Close: 'Закрити',
  Stop: 'Зупинити',
  Remove: 'Прибрати',
  'Loading…': 'Завантаження…',
  From: 'Від',
  Until: 'До',
  Password: 'Пароль',

  // The language itself.
  Language: 'Мова',
  'Only a part of the app is in this language yet; the rest is in English.':
    'Цією мовою поки що лише частина програми, решта — англійською.',
  'This language could not be loaded.': 'Не вдалося завантажити цю мову.',

  // The app lock.
  '{count} s': '{count} с',
  '{count} min': '{count} хв',
  'A PIN is 4 to 12 digits.': 'PIN-код — це від 4 до 12 цифр.',
  'The two are not the same.': 'PIN-коди не збігаються.',
  'Too many wrong tries. Wait {time}.':
    'Забагато невдалих спроб. Зачекайте {time}.',
  'That is not the code.': 'Це не той код.',
  'That is not the PIN.': 'Це не той PIN-код.',
  'Wait {time} before the next try.':
    'Зачекайте {time} перед наступною спробою.',
  'App locked': 'Програму заблоковано',
  Locked: 'Заблоковано',
  'The saved lock cannot be read, so the app stays shut. Nothing was deleted. The only way in is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost.':
    'Збережене блокування не вдається прочитати, тож програма лишається закритою. Нічого не видалено. Увійти можна, лише якщо самостійно видалити дані програми на цьому пристрої: тоді вона вийде з облікових записів, а те, що є лише тут, наприклад збережені видалені повідомлення, буде втрачено.',
  'Recovery code': 'Код відновлення',
  PIN: 'PIN-код',
  Unlock: 'Розблокувати',
  'Use fingerprint': 'Відбиток пальця',
  'Use the PIN': 'Ввести PIN-код',
  'Forgot the PIN?': 'Забули PIN-код?',
  'The code was shown when the lock was made. It opens the app and takes the lock away; nothing is deleted. Without the PIN and the code the only way left is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost.':
    'Код було показано, коли створювали блокування. Він відкриває програму й вимикає блокування; нічого не видаляється. Без PIN-коду й цього коду лишається тільки самостійно видалити дані програми на цьому пристрої: тоді вона вийде з облікових записів, а те, що є лише тут, наприклад збережені видалені повідомлення, буде втрачено.',
  'As soon as I leave the app': 'Щойно я виходжу з програми',
  'After 1 minute': 'Через 1 хвилину',
  'After 5 minutes': 'Через 5 хвилин',
  'After 1 hour': 'Через 1 годину',
  'Only at the start and by hand': 'Лише під час запуску та вручну',
  'App lock': 'Блокування програми',
  'Write this recovery code down and keep it away from this device. It is the only way in when you forget the PIN, and it is not shown again.':
    'Запишіть цей код відновлення і зберігайте його окремо від пристрою. Якщо ви забудете PIN-код, увійти можна буде лише з ним, і більше його не буде показано.',
  'I wrote it down, turn the lock on': 'Записано, увімкнути блокування',
  'New PIN': 'Новий PIN-код',
  'New PIN again': 'Новий PIN-код ще раз',
  'Save PIN': 'Зберегти PIN-код',
  'Turn off': 'Вимкнути',
  'A PIN keeps out someone who picks up this device. It does not encrypt the files on it, and while it is locked, notifications say only that there is a new message.':
    'PIN-код не впустить того, хто візьме цей пристрій у руки. Файлів на ньому він не шифрує. Поки програму заблоковано, сповіщення повідомляють лише про те, що є нове повідомлення.',
  'Set a PIN': 'Установити PIN-код',
  'Lock##when': 'Блокувати',
  'Open with fingerprint': 'Відкривати відбитком пальця',
  'Show names and text in notifications while locked':
    'Показувати імена й текст у сповіщеннях, поки заблоковано',
  'Lock now': 'Заблокувати зараз',
  'Turn the lock off': 'Вимкнути блокування',

  // What loads by itself.
  Always: 'Завжди',
  'Not on mobile data': 'Не через мобільний інтернет',
  Never: 'Ніколи',
  'Load photos by themselves': 'Завантажувати фото автоматично',
  'Load GIFs by themselves': 'Завантажувати GIF автоматично',
  'Everything else loads when you tap it.':
    'Решта завантажується, коли ви її торкнетеся.',

  // Saving a chat to files.
  'The files could not be written to that folder.':
    'Не вдалося записати файли до цієї папки.',
  '{count} messages': {
    one: '{count} повідомлення',
    few: '{count} повідомлення',
    many: '{count} повідомлень',
    other: '{count} повідомлення',
  },
  '{count} files': {
    one: '{count} файл',
    few: '{count} файли',
    many: '{count} файлів',
    other: '{count} файлу',
  },
  'All messages of “{title}” go to a new folder in the one you pick. No other chat is saved.':
    'Усі повідомлення чату «{title}» буде збережено в новій папці всередині тієї, яку ви виберете. Інші чати не зберігаються.',
  'With photos, videos and files': 'З фото, відео та файлами',
  'The files are not encrypted: anyone who opens the folder can read them. A long chat takes a while, as it is loaded page by page. Self-destructing media you did not open is left out.':
    'Файли не зашифровано: їх може прочитати кожен, хто відкриє папку. Довгий чат зберігається не одразу, бо завантажується частинами. Самознищувані медіа, яких ви не відкривали, не зберігаються.',
  'Choose a folder': 'Вибрати папку',
  'Saving: {what}…': 'Збереження: {what}…',
  'Saved {what} to the folder you picked.':
    'Збережено у вибраній папці: {what}.',
  'Saved {what} to {folder}.': 'Збережено в {folder}: {what}.',
  '{count} files could not be loaded; the messages say which.': {
    one: 'Не вдалося завантажити {count} файл; у повідомленнях зазначено, який саме.',
    few: 'Не вдалося завантажити {count} файли; у повідомленнях зазначено, які саме.',
    many: 'Не вдалося завантажити {count} файлів; у повідомленнях зазначено, які саме.',
    other:
      'Не вдалося завантажити {count} файлу; у повідомленнях зазначено, які саме.',
  },
  'Save chat to files': 'Зберегти чат у файли',
  'Stop saving': 'Зупинити збереження',
  'Close saving': 'Закрити збереження',

  // How the app looks.
  Sea: 'Море',
  Forest: 'Ліс',
  Plum: 'Слива',
  Brick: 'Цегла',
  Slate: 'Сланець',
  Mist: 'Туман',
  Meadow: 'Лука',
  Dusk: 'Сутінки',
  Sand: 'Пісок',
  'Black and white': 'Чорне й біле',
  Small: 'Малий',
  'Usual##text size': 'Звичайний',
  Large: 'Великий',
  Larger: 'Більший',
  Largest: 'Найбільший',
  'This picture could not be read.': 'Не вдалося прочитати це зображення.',
  'This picture could not be used.': 'Не вдалося використати це зображення.',
  Look: 'Вигляд',
  'Night mode': 'Нічний режим',
  'By hand': 'Вручну',
  'As this device has it': 'Як на цьому пристрої',
  'At night': 'Уночі',
  'Text size': 'Розмір тексту',
  Colours: 'Кольори',
  'Usual##colours': 'Звичайні',
  Background: 'Тло',
  Plain: 'Без малюнка',
  'My picture': 'Моє зображення',
  'Choose a picture': 'Вибрати зображення',
  'Background picture': 'Зображення тла',
  'Only on this device; nobody else sees it.':
    'Лише на цьому пристрої; більше ніхто цього не бачить.',
  'Chat theme': 'Тема чату',
  'Usual##chat theme': 'Звичайна',
  'Both of you see it.': 'Її бачите ви обоє.',

  // Proxies.
  'Enter the address of the proxy.': 'Введіть адресу проксі.',
  'The address must be numbers, such as 192.0.2.1. Look the name up first.':
    'Адреса має складатися з чисел, наприклад 192.0.2.1. Спершу дізнайтеся адресу за назвою.',
  'The port is a number from 1 to 65535.': 'Порт — це число від 1 до 65535.',
  'Enter the secret of the proxy.': 'Введіть секрет проксі.',
  'The network answered something unexpected.': 'Мережа відповіла неочікувано.',
  'It works: the answer took {count} ms.':
    'Працює: відповідь надійшла за {count} мс.',
  'The address was found.': 'Адресу знайдено.',
  "{network}'s own": 'Власний, {network}',
  Kind: 'Тип',
  Address: 'Адреса',
  'Look up the name?': 'Дізнатися адресу за назвою?',
  'Your DNS server will learn that you look for {server}.':
    'Ваш DNS-сервер дізнається, що ви шукаєте {server}.',
  'Look up': 'Дізнатися',
  'Look up its address': 'Дізнатися адресу',
  Port: 'Порт',
  Secret: 'Секрет',
  'User name': 'Ім’я користувача',
  'Save and use': 'Зберегти й використовувати',
  'Go without a proxy?': 'Вимкнути проксі?',
  'Without a proxy {network} sees your own address, and your provider sees that you use {network}.':
    'Без проксі {network} бачить вашу справжню адресу, а ваш провайдер бачить, що ви користуєтеся {network}.',
  'Go without': 'Вимкнути проксі',
  Proxies: 'Проксі',
  'No proxy': 'Без проксі',
  'Try##a proxy': 'Перевірити',
  'Try {proxy}': 'Перевірити {proxy}',
  'Remove {proxy}': 'Прибрати {proxy}',
  'Add a proxy': 'Додати проксі',
  'Proxy for {network}': 'Проксі для {network}',
  'Close proxies': 'Закрити список проксі',
  "For all your {network} accounts, and for {network} only: other networks, maps, links and a phone's push service go without it. While the proxy does not answer, {network} stays offline. That was checked on Linux, connection by connection, and not yet on a phone.":
    'Для всіх ваших облікових записів {network} і лише для {network}: інші мережі, карти, посилання та служба push-сповіщень телефона працюють без нього. Поки проксі не відповідає, {network} лишається офлайн. Це перевірено на Linux, з’єднання за з’єднанням, але ще не на телефоні.',

  // The panels of an account.
  Back: 'Назад',
  Save: 'Зберегти',
  Continue: 'Продовжити',
  'Are you sure?': 'Ви впевнені?',
  'Nobody was found.': 'Нікого не знайдено.',
  'Settings of {account}': 'Налаштування: {account}',
  'Close account settings': 'Закрити налаштування облікового запису',
  'Name and username': 'Ім’я та ім’я користувача',
  Privacy: 'Приватність',
  'Disappearing messages in new chats': 'Зникомі повідомлення в нових чатах',
  'Blocked people': 'Заблоковані люди',
  Spam: 'Спам',
  Devices: 'Пристрої',
  'Password and login e-mail': 'Пароль і пошта для входу',
  Passkeys: 'Ключі доступу',
  Storage: 'Сховище',

  // Days and timers.
  'today at {time}': 'сьогодні о {time}',
  'Off##timer': 'Вимкнено',
  '{count} years': {
    one: '{count} рік',
    few: '{count} роки',
    many: '{count} років',
    other: '{count} року',
  },
  '{count} months': {
    one: '{count} місяць',
    few: '{count} місяці',
    many: '{count} місяців',
    other: '{count} місяця',
  },
  '{count} weeks': {
    one: '{count} тиждень',
    few: '{count} тижні',
    many: '{count} тижнів',
    other: '{count} тижня',
  },
  '{count} days': {
    one: '{count} день',
    few: '{count} дні',
    many: '{count} днів',
    other: '{count} дня',
  },
  '{count} hours': {
    one: '{count} година',
    few: '{count} години',
    many: '{count} годин',
    other: '{count} години',
  },
  '{count} minutes': {
    one: '{count} хвилина',
    few: '{count} хвилини',
    many: '{count} хвилин',
    other: '{count} хвилини',
  },
  '{count} seconds': {
    one: '{count} секунда',
    few: '{count} секунди',
    many: '{count} секунд',
    other: '{count} секунди',
  },
  'Delete messages after': 'Видаляти повідомлення через',
  'For chats that begin from now on, for everyone in them. This app keeps what it received.':
    'Для чатів, які почнуться відтепер, і для всіх їхніх учасників. Ця програма зберігає те, що отримала.',

  // Devices.
  'Unknown device': 'Невідомий пристрій',
  'This app': 'Ця програма',
  'Last used {when}': 'Остання активність: {when}',
  'logged in {day}': 'вхід: {day}',
  'Not confirmed yet. If this was not you, log it out and change your password.':
    'Ще не підтверджено. Якщо це були не ви, завершіть цей сеанс і змініть пароль.',
  'Log out': 'Вийти',
  'Log out {device}': 'Вийти на пристрої {device}',
  'Log out {device}? It will have to log in again to use this account.':
    'Вийти з облікового запису на пристрої «{device}»? Щоб користуватися ним далі, там доведеться ввійти знову.',
  '{device} loses this account at once, with anything not sent from it and its secret chats. This cannot be taken back. Log it out?':
    'Пристрій «{device}» одразу втратить цей обліковий запис разом із ненадісланим і секретними чатами. Скасувати це не можна. Вийти?',
  'The other device shows a QR code when it logs in. Scan it with any QR reader and put the link it holds here. Whoever has that link gets into the account, so use only one from your own device.':
    'Під час входу інший пристрій показує QR-код. Відскануйте його будь-яким сканером і вставте сюди посилання з нього. Хто має це посилання, той отримає доступ до облікового запису, тож використовуйте лише посилання зі свого пристрою.',
  'Login link': 'Посилання для входу',
  'Let it in': 'Дозволити вхід',
  'The device that shows this code will read and write everything in this account. Is it yours?':
    'Пристрій, який показує цей код, зможе читати й писати все в цьому обліковому записі. Він ваш?',
  'Log in a new device': 'Увійти на новому пристрої',
  'Log out all other devices': 'Вийти на всіх інших пристроях',
  'Log out every device but this one?': 'Вийти на всіх пристроях, крім цього?',
  'All of them lose this account at once, with anything not sent from them and their secret chats. This cannot be taken back. Log them all out?':
    'Усі вони одразу втратять цей обліковий запис разом із ненадісланим і секретними чатами. Скасувати це не можна. Вийти на всіх?',
  'Log out all': 'Вийти на всіх',
  'Unused devices': 'Невикористовувані пристрої',
  'Log out after': 'Виходити через',

  // The own details.
  Name: 'Ім’я',
  'Last name': 'Прізвище',
  'A name has at most {limit} characters.':
    'В імені може бути щонайбільше {limit} символів.',
  'Save the name': 'Зберегти ім’я',
  Username: 'Ім’я користувача',
  'Whoever knows it finds this account without its number. Leave it empty to have none.':
    'Хто його знає, знайде цей обліковий запис без номера. Лишіть поле порожнім, якщо воно вам не потрібне.',
  'Whoever knows it finds this account without its number, at {link}. Leave it empty to have none.':
    'Хто його знає, знайде цей обліковий запис без номера за адресою {link}. Лишіть поле порожнім, якщо воно вам не потрібне.',
  'Save the username': 'Зберегти ім’я користувача',
  'Give up the username {username}? Anyone may take it then.':
    'Відмовитися від імені користувача {username}? Тоді його зможе зайняти будь-хто.',
  'Give it up': 'Відмовитися',
  Birthday: 'День народження',
  Day: 'День',
  Month: 'Місяць',
  'Year (may be left out)': 'Рік (необов’язково)',
  'Remove the birthday': 'Прибрати день народження',
  'Save the birthday': 'Зберегти день народження',
  'Colour of the name': 'Колір імені',
  'Colour {number}': 'Колір {number}',
  Number: 'Номер',
  'It is changed in the network’s own app: a mistake there would lose the account.':
    'Його змінюють у власній програмі мережі: через помилку можна втратити обліковий запис.',

  // Who may see and reach the account.
  'Last seen': 'Час останнього відвідування',
  'Online now': 'Зараз онлайн',
  'Profile photo': 'Фото профілю',
  Bio: 'Про себе',
  'Phone number': 'Номер телефону',
  'Finding you by your number': 'Пошук вас за номером',
  'Your name on forwarded messages': 'Ваше ім’я в пересланих повідомленнях',
  'Writing to you first': 'Хто може написати вам першим',
  Calls: 'Дзвінки',
  'Adding you to groups': 'Додавання вас до груп',
  'Voice and video messages': 'Голосові та відеоповідомлення',
  'Read receipts': 'Сповіщення про прочитання',
  Stories: 'Історії',
  Everyone: 'Усі',
  Contacts: 'Контакти',
  Nobody: 'Ніхто',
  'Always allowed': 'Завжди дозволено',
  'Never allowed': 'Ніколи не дозволено',
  'No one is named.': 'Нікого не вказано.',
  'Remove {person}': 'Прибрати: {person}',
  'Name someone': 'Додати виняток',
  'Name, username or number': 'Ім’я, ім’я користувача або номер',
  Find: 'Знайти',
  Found: 'Знайдено',
  'Always##allowed': 'Завжди',
  'Never##allowed': 'Ніколи',
  'Always allow {person}': 'Завжди дозволяти: {person}',
  'Never allow {person}': 'Ніколи не дозволяти: {person}',
  'No one is blocked.': 'Нікого не заблоковано.',
  'They cannot write to you, call you or see when you were last here.':
    'Вони не можуть писати вам, телефонувати й бачити, коли ви були тут востаннє.',
  Unblock: 'Розблокувати',
  'Unblock {person}': 'Розблокувати: {person}',
  'Show more': 'Показати ще',

  // Storage.
  Photos: 'Фото',
  Videos: 'Відео',
  Music: 'Музика',
  Files: 'Файли',
  'Small pictures and stickers': 'Маленькі зображення та стікери',
  Other: 'Інше',
  Everything: 'Усе',
  'Unused for 3 days': 'Не використане 3 дні',
  'Unused for a week': 'Не використане тиждень',
  'Unused for a month': 'Не використане місяць',
  '{what}: the files are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here.':
    '{what}: файли буде видалено з цього пристрою і завантажено знову, коли ви їх відкриєте. Повідомлення лишаться, як і все, що є тільки тут.',
  '{what}: the files not opened lately are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here.':
    '{what}: файли, які давно не відкривали, буде видалено з цього пристрою і завантажено знову, коли ви їх відкриєте. Повідомлення лишаться, як і все, що є тільки тут.',
  Clear: 'Очистити',
  'Clear##what': 'Що очищати',
  'Clear {what}': 'Очистити: {what}',
  '{files} of files that can be loaded again, {messages} of messages.':
    '{files} — файли, які можна завантажити знову, {messages} — повідомлення.',
  'Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs ({size}).':
    'Очищення ніколи не видаляє того, що є лише на цьому пристрої: збережених видалених повідомлень, збережених самознищуваних медіа та ваших пісень ({size}).',
  'Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs.':
    'Очищення ніколи не видаляє того, що є лише на цьому пристрої: збережених видалених повідомлень, збережених самознищуваних медіа та ваших пісень.',
  'Clear all files': 'Очистити всі файли',
  'All chats': 'Усі чати',
  'By kind': 'За типом',
  'By chat': 'За чатом',
  'Nothing.': 'Нічого.',

  // The password, the e-mail addresses and the passkeys.
  'If you forget it and have no recovery address, the account can be lost for good. Have you written it down?':
    'Якщо ви його забудете й не матимете адреси для відновлення, обліковий запис можна втратити назавжди. Ви його записали?',
  'New password': 'Новий пароль',
  'The same again': 'Ще раз',
  'Hint, seen by whoever logs in': 'Підказка, її бачить кожен, хто входить',
  'It is asked after the login code on every new device. The recovery address gets a code if you forget it.':
    'Його запитують після коду для входу на кожному новому пристрої. Якщо ви його забудете, код надійде на адресу для відновлення.',
  'Recovery e-mail': 'Пошта для відновлення',
  'Set password': 'Установити пароль',
  'Set the password without a recovery address? Nobody can bring it back then.':
    'Установити пароль без адреси для відновлення? Тоді його ніхто не зможе відновити.',
  'Set this password? Every new login will ask for it.':
    'Установити цей пароль? Його запитуватимуть під час кожного нового входу.',
  'The old password stops working at once.':
    'Старий пароль одразу перестане діяти.',
  'Password now': 'Поточний пароль',
  'Change password': 'Змінити пароль',
  'Change the password? Every new login will ask for the new one.':
    'Змінити пароль? Під час кожного нового входу запитуватимуть новий.',
  'Without it, whoever can read your login code gets into the account.':
    'Без нього до облікового запису потрапить кожен, хто може прочитати ваш код для входу.',
  'Turn the password off?': 'Вимкнути пароль?',
  'The login code alone will open the account. Turn it off?':
    'Для входу вистачатиме самого коду. Вимкнути?',
  'A code goes to the new address. Until it is confirmed, the old one stays.':
    'На нову адресу надійде код. Поки її не підтверджено, діє стара.',
  'Send the code': 'Надіслати код',
  'Use {email} to recover the password?': 'Відновлювати пароль через {email}?',
  'Whoever reads {email} can replace the password. Is the address right, and yours?':
    'Хто читає {email}, той може замінити пароль. Адреса правильна й ваша?',
  'A code went to the recovery address. With it you can set a new password.':
    'На адресу для відновлення надіслано код. З ним можна встановити новий пароль.',
  'A code went to {to}. With it you can set a new password.':
    'Код надіслано на {to}. З ним можна встановити новий пароль.',
  Code: 'Код',
  'Set the new password': 'Установити новий пароль',
  'Replace the forgotten password with this one?':
    'Замінити забутий пароль на цей?',
  'Login codes go to this address. The old one works until the new one is confirmed.':
    'На цю адресу надходять коди для входу. Стара діє, поки нову не підтверджено.',
  'New login e-mail': 'Нова пошта для входу',
  'Change the login e-mail to {email}?': 'Змінити пошту для входу на {email}?',
  'Without {email} you may not be able to log in again. Is the address right, and yours?':
    'Без {email} ви, можливо, не зможете ввійти знову. Адреса правильна й ваша?',
  'A code went to the new address. The login e-mail changes once you enter it.':
    'На нову адресу надіслано код. Пошта для входу зміниться, щойно ви його введете.',
  'A code went to {to}. The login e-mail changes once you enter it.':
    'Код надіслано на {to}. Пошта для входу зміниться, щойно ви його введете.',
  Confirm: 'Підтвердити',
  'Enter the code sent to the address.': 'Введіть код, надісланий на адресу.',
  'Enter the code sent to {to}.': 'Введіть код, надісланий на {to}.',
  'The password is on.': 'Пароль увімкнено.',
  'The password is on. Hint: {hint}': 'Пароль увімкнено. Підказка: {hint}',
  'There is no password: the login code alone opens the account.':
    'Пароля немає: для входу вистачає самого коду.',
  'Change recovery e-mail': 'Змінити пошту для відновлення',
  'Add recovery e-mail': 'Додати пошту для відновлення',
  'Forgot password?': 'Забули пароль?',
  'Send a code to the recovery address?':
    'Надіслати код на адресу для відновлення?',
  'Set a password': 'Установити пароль',
  'It has no recovery address: if you forget it, nobody can bring it back.':
    'Адреси для відновлення немає: якщо ви забудете пароль, його ніхто не зможе відновити.',
  'The recovery address {to} waits for its code.':
    'Адреса для відновлення {to} чекає на код.',
  'Enter the code': 'Ввести код',
  'Drop the address': 'Прибрати адресу',
  'Login e-mail': 'Пошта для входу',
  None: 'Немає',
  'Change login e-mail': 'Змінити пошту для входу',
  'This account has no passkeys. They are added in the network’s own app.':
    'У цього облікового запису немає ключів доступу. Їх додають у власній програмі мережі.',
  'Each opens the account without a code. New ones are added in the network’s own app.':
    'Кожен відкриває обліковий запис без коду. Нові додають у власній програмі мережі.',
  'Added {day}': 'Додано {day}',
  'last used {day}': 'останнє використання: {day}',
  'never used': 'не використовувався',
  'Remove the passkey {name}?': 'Прибрати ключ доступу «{name}»?',
  'It will not open the account any more, and cannot be put back from here. Remove it?':
    'Він більше не відкриватиме обліковий запис, і повернути його звідси не можна. Прибрати?',
  'Remove the passkey {name}': 'Прибрати ключ доступу {name}',

  // The switch for being seen online.
  'Show when you’re online': 'Показувати, коли ви онлайн',
  'On##switch': 'Увімкнено',
  'Off##switch': 'Вимкнено',
  'People you follow and anyone you message see when you are online or last were. Turned off, you do not see it of others either.':
    'Люди, на яких ви підписані, і всі, кому ви пишете, бачать, коли ви онлайн або були востаннє. Якщо вимкнути, ви теж не бачитимете цього в інших.',
  'Ghost mode is on in this app, so it does not show you as online.':
    'У цій програмі ввімкнено режим привида, тож вона не показує, що ви онлайн.',

  // Spam.
  'Nothing is held as spam.': 'У спамі нічого немає.',
  '“Not spam” puts a chat back in the chat list. Whoever is in it can write to you again.':
    '«Не спам» повертає чат до списку чатів. Його учасники знову зможуть вам писати.',
  'Not spam': 'Не спам',
  '{chat} is not spam': '{chat} — не спам',

  // Servers made and run from the app.
  'New server': 'Новий сервер',
  'Groups of topics': 'Групи тем',
  'Delete topic': 'Видалити тему',
  'Delete server': 'Видалити сервер',
  'Server name': 'Назва сервера',
  'The server’s picture': 'Зображення сервера',
  'No picture': 'Без зображення',
  Create: 'Створити',
  'What it is for': 'Для чого вона',
  Messages: 'Повідомлення',
  'Posts, each with its own messages': 'Дописи, кожен зі своїми повідомленнями',
  'Voice (here only its messages)': 'Голосова (тут лише її повідомлення)',
  'Group of topics': 'Група тем',
  'What may be written in it': 'Що в ній можна писати',
  'No groups yet': 'Груп ще немає',
  Delete: 'Видалити',
  'The topics of a deleted group stay.': 'Теми видаленої групи залишаються.',
  'New group’s name': 'Назва нової групи',
  'Name of the group {name}': 'Назва групи {name}',
  Add: 'Додати',
  Voice: 'Голосова',
  'Delete {name} with all that is written in it? It goes for everyone, and cannot be brought back.':
    'Видалити {name} з усім, що там написано? Тема зникне для всіх, і повернути її не можна.',
  'Delete {name} with all its topics and messages? It goes for everyone in it, and cannot be brought back.':
    'Видалити {name} з усіма темами й повідомленнями? Сервер зникне для всіх, і повернути його не можна.',
}

/**
 * Ukrainian. Written by a machine: a speaker has to read it before it is
 * called good (docs/plans/languages.md).
 */
import type { Patterns } from '../patterns'
import type { Words } from '../words'
import fromRust from './fromRust.uk.json'
import table from './patterns.uk.json'

/** What the core and the desktop app say, by who says it. */
export { fromRust }

/** Those of its sentences that have values in them. */
export const patterns: Patterns = table

export const words: Words = {
  // What many places say.
  '{names} and {count} more': '{names} та ще {count}',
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
  'A machine made this translation; nobody who speaks the language has read it yet.':
    'Цей переклад зробила машина; ніхто, хто володіє мовою, його ще не читав.',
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
  'Loading by itself': 'Автоматичне завантаження',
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
  '{count} messages##selected': {
    one: 'Вибрано: {count}',
    few: 'Вибрано: {count}',
    many: 'Вибрано: {count}',
    other: 'Вибрано: {count}',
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
  'Is this how it should look?': 'Отак має бути?',
  'Just like this': 'Саме так',
  Style: 'Стиль',
  'Usual##style': 'Звичайний',
  'Rounded cards over a background': 'Заокруглені картки на тлі',
  'Story##under the plus': 'Історія',
  Gallery: 'Галерея',
  'Soft bubbles in a gradient, rings and room':
    'М’які бульбашки з переливом, кільця й простір',
  Reference: 'Довідник',
  'Thin lines and tight type, like documentation':
    'Тонкі лінії та щільний текст, як у документації',
  Terminal: 'Термінал',
  'Chats as a log, in letters of one width':
    'Чати як журнал, літерами однакової ширини',
  Broadsheet: 'Газета',
  'Serif letters on paper, rules instead of boxes':
    'Літери із зарубками на папері, лінійки замість рамок',
  Blocks: 'Блоки',
  'Heavy lines, hard shadows, loud colours':
    'Грубі лінії, різкі тіні, яскраві кольори',
  Mira: 'Міра',
  'Yes!': 'Так!',
  'Tea at seven?': 'Чай о сьомій?',
  'With cake.': 'З тортом.',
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
  'Name##chat': 'Назва',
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
  'Turn off the password': 'Вимкнути пароль',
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
  'Ghost mode is on in this app, so it does not show you as online.':
    'У цій програмі ввімкнено режим привида, тож вона не показує, що ви онлайн.',

  // Spam.
  'Nothing is held as spam.': 'У спамі нічого немає.',
  '“Not spam” puts a chat back in the chat list. Whoever is in it can write to you again.':
    '«Не спам» повертає чат до списку чатів. Його учасники знову зможуть вам писати.',
  'Not spam': 'Не спам',
  '{chat} is not spam': '{chat} — не спам',

  // accountManager
  Connected: 'З’єднано',
  'Logged out': 'Вихід виконано',
  'Waiting for network…': 'Очікування мережі…',
  'Added twice': 'Додано двічі',
  '{named}, {network}, added twice': '{named}, {network}, додано двічі',
  'Privacy and security': 'Приватність і безпека',
  'Photos of {named}': 'Фото: {named}',
  'Status of {named}': 'Статус: {named}',
  Status: 'Статус',
  'Bio of {named}': 'Про себе: {named}',
  'Folders of {named}': 'Папки: {named}',
  'Quick replies of {named}': 'Швидкі відповіді: {named}',
  'Settings of {named}': 'Налаштування: {named}',
  Settings: 'Налаштування',
  'Remove {named}': 'Прибрати: {named}',
  'Log out of {named}': 'Вийти: {named}',
  'Its chats are in the list once already. Removing it here leaves the other login as it is.':
    'Його чати вже є в списку. Якщо прибрати його тут, інший вхід лишиться без змін.',
  'Log in again': 'Увійти знову',
  'Add account': 'Додати обліковий запис',
  'Saved messages of': 'Збережені повідомлення: чиї?',
  'Starred messages of': 'Повідомлення із зіркою: чиї?',
  'Open with': 'Відкрити через',

  // accountTrouble
  '{name} wants you to confirm something on its own site.':
    '{name} просить підтвердити щось на власному сайті.',
  'I’ve done it': 'Готово',
  'Try again': 'Спробувати ще раз',
  'Chats not loaded': 'Чати не завантажено',
  'Open {network}': 'Відкрити {network}',
  'No archived chats': 'Немає архівованих чатів',
  'No chats': 'Немає чатів',
  'The chats could not be loaded.': 'Не вдалося завантажити чати.',
  'Loading chats…': 'Завантаження чатів…',
  'The chats show here once the account is connected.':
    'Чати з’являться тут, коли обліковий запис з’єднається.',
  'Messenger has no chats in this account’s inbox. Message requests are in Messenger only.':
    'У вхідних цього облікового запису Messenger немає чатів. Запити на листування є лише в самому Messenger.',

  // backup
  'Earlier messages now load as you scroll up':
    'Давніші повідомлення тепер завантажуються, коли ви гортаєте вгору',
  'Finish restoring earlier messages':
    'Завершити відновлення давніших повідомлень',
  'Restore earlier messages': 'Відновити давніші повідомлення',
  '1 PIN attempt is left.': 'Лишилася 1 спроба ввести PIN-код.',
  '{count} PIN attempts are left. Sending a PIN can use one, even when it is right.':
    {
      one: 'Лишилася {count} спроба ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний.',
      few: 'Лишилося {count} спроби ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний.',
      many: 'Лишилося {count} спроб ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний.',
      other:
        'Лишилося {count} спроби ввести PIN-код. Надсилання PIN-коду може витратити спробу, навіть якщо він правильний.',
    },
  'Open the backup with': 'Чим відкрити резервну копію',
  '40 letters and digits': '40 літер і цифр',
  '6 digits': '6 цифр',
  Hide: 'Сховати',
  Show: 'Показати',
  'The recovery code is the one Messenger gave you to save when secure storage was set up. Using it spends no PIN attempts.':
    'Код відновлення — це той, який Messenger дав вам зберегти, коли налаштовували безпечне сховище. Він не витрачає спроб ввести PIN-код.',
  'After too many wrong PINs, Messenger stops accepting the PIN for good. First check how many attempts are left; checking uses none.':
    'Після надто багатьох неправильних PIN-кодів Messenger назавжди перестане їх приймати. Спершу перевірте, скільки спроб лишилося: перевірка їх не витрачає.',
  'Adding this app to your backup was begun, but Messenger’s answer did not arrive. Finishing sends the same request once more; the PIN or code is not needed again.':
    'Додавання цієї програми до резервної копії розпочато, але відповідь Messenger не надійшла. Завершення надішле той самий запит ще раз; PIN-код чи код відновлення більше не потрібні.',
  'Messenger keeps an encrypted backup of your end-to-end encrypted chats. Restoring adds this app to that backup as one more device and changes nothing else in it. Facebook may log this account out here because of it.':
    'Messenger зберігає зашифровану резервну копію ваших чатів із наскрізним шифруванням. Відновлення додає до неї цю програму як ще один пристрій і більше нічого в ній не змінює. Через це Facebook може завершити тут сеанс цього облікового запису.',
  'Checking…': 'Перевірка…',
  'Restoring…': 'Відновлення…',
  'Check attempts': 'Перевірити спроби',
  Finish: 'Завершити',
  Restore: 'Відновити',

  // cloneLogin
  'Some accounts have to log in again for these.':
    'Для цього в деякі облікові записи треба ввійти знову.',
  'Show accounts': 'Показати облікові записи',
  'Telegram does not send native notifications to the login it has here.':
    'Telegram не надсилає системних сповіщень для входу, який є тут.',
  'Log in again for native notifications':
    'Увійти знову заради системних сповіщень',
  'This logs {title} in to Telegram once more on this phone. The login you have here approves it, so no phone number or code is needed.':
    'Це ще раз виконає вхід {title} у Telegram на цьому телефоні. Його підтвердить вхід, який уже є тут, тож номер телефону й код не потрібні.',
  'A new device will appear in Telegram’s list of devices. The old one stays there until you end it. Your chats and this app’s settings stay as they are.':
    'У списку пристроїв Telegram з’явиться новий пристрій. Старий лишиться, доки ви його не завершите. Ваші чати й налаштування цієї програми не зміняться.',
  'This account has two-step verification. Enter its password to finish.':
    'У цього облікового запису ввімкнено двоетапну перевірку. Щоб завершити, введіть його пароль.',
  'Logging in…': 'Вхід…',
  'Log in': 'Увійти',

  // muteMenu
  'For an hour': 'На годину',
  'Until…': 'До…',
  'Until unmuted': 'Доки не ввімкну',
  Sounds: 'Звуки',

  // ghostView
  'As in Settings': 'Як усюди',
  'As in the whole chat': 'Як у всьому чаті',
  'On with {name}': 'Увімкнено: {name}',
  'Off with {name}': 'Вимкнено: {name}',
  'Only in this chat': 'Лише в цьому чаті',
  'this app': 'ця програма',
  'On {names} you two no longer see when the other is online.':
    '{names}: ви двоє більше не бачите, коли інший онлайн.',
  'Where {on} shows you online, everybody sees it: only ghost mode in Settings hides that.':
    'Якщо {on} показує вас онлайн, це бачать усі: приховати це може лише режим привида в налаштуваннях.',
  ' on {networks}': ' у {networks}',
  '{name} does not see what you read or play, or that you type{where}. {online}':
    '{name} не бачить, що ви читаєте, відтворюєте чи набираєте{where}. {online}',
  '{name} sees what you read and play, and that you type{where}, also with ghost mode on in Settings. Your online status still follows Settings.':
    '{name} бачить, що ви читаєте, відтворюєте й набираєте{where}, навіть коли в налаштуваннях увімкнено режим привида. Ваш статус «онлайн» і далі залежить від налаштувань.',
  'Ghost mode could not be saved. It works now, but may be off when the app starts again.':
    'Не вдалося зберегти режим привида. Зараз він діє, але після перезапуску програми може бути вимкнений.',
  '{name} does not see what you read or play here, or that you type.':
    '{name} не бачить, що ви тут читаєте, відтворюєте чи набираєте.',
  'What is chosen here goes before Settings.':
    'Вибране тут важить більше за налаштування.',
  'This account is logged out, so nothing can be sent from it.':
    'З цього облікового запису вийшли, тож надіслати з нього нічого не можна.',
  'Ghost mode is on in Settings.': 'У налаштуваннях режим привида ввімкнено.',
  'Ghost mode is off in Settings.': 'У налаштуваннях режим привида вимкнено.',

  // phoneForm
  Country: 'Країна',
  'Country code': 'Код країни',
  'Choose the country': 'Виберіть країну',
  'Choose the country of the number': 'Виберіть країну номера',
  'Unknown code': 'Невідомий код',
  'You can paste the whole number here too.':
    'Сюди можна вставити й увесь номер.',
  'Will be sent as': 'Буде надіслано як',
  'Digits after the code: {count}, usually {usual}.':
    'Цифр після коду: {count}, зазвичай {usual}.',
  'Search by name or code': 'Пошук за назвою або кодом',
  'Countries found: {count}': 'Знайдено країн: {count}',
  Suggested: 'Пропоновані',
  'All countries': 'Усі країни',
  'No country by that name or code': 'Немає країни з такою назвою чи кодом',

  // loginView
  'Passkey login is not available in this client. Use the QR code or your phone number.':
    'Вхід за ключем доступу тут недоступний. Скористайтеся QR-кодом або номером телефону.',
  'Log in by phone number': 'Увійти за номером телефону',
  'Log in by QR code': 'Увійти за QR-кодом',
  'Log in by passkey': 'Увійти за ключем доступу',
  'Open Telegram on your phone': 'Відкрийте Telegram на телефоні',
  'Go to Settings → Devices → Add Device':
    'Перейдіть у Налаштування → Пристрої → Під’єднати пристрій (Settings → Devices → Add Device)',
  'Point your phone at this screen to confirm login':
    'Наведіть телефон на цей екран, щоб підтвердити вхід',
  'Enter your phone number. The country follows its code.':
    'Введіть свій номер телефону. Країна визначається за кодом.',
  Next: 'Далі',
  'Scan with Telegram app on your phone':
    'Відскануйте програмою Telegram на телефоні',
  'Enter code': 'Введіть код',
  'Login code': 'Код для входу',
  'Enter your e-mail': 'Введіть свою електронну пошту',
  'E-mail address': 'Адреса електронної пошти',
  'Check your e-mail': 'Перевірте пошту',
  'E-mail code': 'Код із листа',
  'Two-step verification': 'Двоетапна перевірка',
  '2FA password': 'Пароль двоетапної перевірки',
  'Enter your Telegram two-step verification password.':
    'Введіть пароль двоетапної перевірки Telegram.',
  'Telegram wants an e-mail address for this account. It sends your login codes there.':
    'Telegram просить електронну адресу для цього облікового запису. Він надсилатиме туди коди для входу.',
  'Enter the login code Telegram sent to your e-mail.':
    'Введіть код для входу, який Telegram надіслав на вашу пошту.',
  'Enter the login code Telegram sent to {address}.':
    'Введіть код для входу, який Telegram надіслав на {address}.',
  'Enter the login code Telegram sent to your app or phone.':
    'Введіть код для входу, який Telegram надіслав у програму або на телефон.',
  'Change number': 'Змінити номер',
  'Log in by QR Code': 'Увійти за QR-кодом',
  'Sign in to Telegram': 'Вхід у Telegram',
  'Telegram login': 'Вхід у Telegram',
  'Telegram login QR code': 'QR-код для входу в Telegram',
  'Connecting to Telegram…': 'З’єднання з Telegram…',

  // networkLogin
  'Getting a code from {app}…': 'Отримання коду від {app}…',
  '{app} login QR code': 'QR-код для входу в {app}',
  'Scan with {app} on your phone to link this app.':
    'Відскануйте програмою {app} на телефоні, щоб під’єднати цю програму.',
  'Open WhatsApp on your phone': 'Відкрийте WhatsApp на телефоні',
  'Go to Settings → Linked devices → Link a device':
    'Перейдіть у Налаштування → Зв’язані пристрої → Зв’язати пристрій (Settings → Linked devices → Link a device)',
  'Point your phone at this screen to scan the code':
    'Наведіть телефон на цей екран, щоб відсканувати код',
  'Enter the phone number of your WhatsApp. You get a code to type in WhatsApp there, also when it is on this same phone.':
    'Введіть номер телефону свого WhatsApp. Ви отримаєте код, який треба ввести там у WhatsApp, навіть якщо він на цьому самому телефоні.',
  'Code {code}': 'Код {code}',
  'Open WhatsApp on your phone. It may show a notification that asks for the code: tap it, and skip the next step':
    'Відкрийте WhatsApp на телефоні. Він може показати сповіщення із запитом коду: торкніться його й пропустіть наступний крок',
  'Go to Settings → Linked devices → Link a device → Link with phone number instead':
    'Перейдіть у Налаштування → Зв’язані пристрої → Зв’язати пристрій → Зв’язати за номером телефону (Settings → Linked devices → Link a device → Link with phone number instead)',
  'Type this code there': 'Введіть там цей код',
  'A code lasts about three minutes, then a new one comes by itself.':
    'Код діє приблизно три хвилини, потім сам з’являється новий.',
  'Use a QR code instead': 'Натомість скористатися QR-кодом',
  'Link with a phone number instead':
    'Натомість під’єднати за номером телефону',
  'Open Signal on your phone': 'Відкрийте Signal на телефоні',
  'Go to Settings → Linked devices → Link a new device':
    'Перейдіть у Налаштування → Зв’язані пристрої → Зв’язати новий пристрій (Settings → Linked devices → Link a new device)',
  'Point your phone at this screen, and choose not to transfer messages':
    'Наведіть телефон на цей екран і виберіть не переносити повідомлення',
  'Older messages stay on your phone: only new ones appear here. A code lasts 90 seconds, then a new one comes by itself.':
    'Старіші повідомлення лишаються на телефоні: тут з’являються лише нові. Код діє 90 секунд, потім сам з’являється новий.',
  'If Signal is on another phone, scan this code there: Settings → Linked devices → Link a new device':
    'Якщо Signal на іншому телефоні, відскануйте цей код там: Налаштування → Зв’язані пристрої → Зв’язати новий пристрій (Settings → Linked devices → Link a new device)',
  'If it is on this phone, take a second device with a camera: a phone, a tablet or a laptop':
    'Якщо він на цьому телефоні, візьміть другий пристрій із камерою: телефон, планшет або ноутбук',
  'Find Link a new device in Signal first, then come back here for a fresh code':
    'Спершу знайдіть у Signal «Зв’язати новий пристрій» (Link a new device), потім поверніться сюди по свіжий код',
  'Photograph this code with the second device, and scan that photo with Signal within 90 seconds':
    'Сфотографуйте цей код другим пристроєм і протягом 90 секунд відскануйте те фото в Signal',
  'Choose not to transfer messages, and come straight back here':
    'Виберіть не переносити повідомлення й одразу поверніться сюди',
  'Signal cannot scan the screen it is on, and takes no link or saved picture. Older messages stay on your phone: only new ones appear here.':
    'Signal не може відсканувати екран, на якому він сам, і не приймає ні посилання, ні збереженого зображення. Старіші повідомлення лишаються на телефоні: тут з’являються лише нові.',
  'Log in to {site} in the window that opened.':
    'Увійдіть у {site} у вікні, що відкрилося.',
  'Opening {site}’s login page…': 'Відкривається сторінка входу {site}…',
  'You give your password to {site} only. The window closes once you are in, and your chats load here: that can take a minute.':
    'Свій пароль ви вводите лише на сайті {site}. Вікно закриється, щойно ви ввійдете, і тут завантажаться ваші чати: це може тривати близько хвилини.',
  'Getting a code from Discord…': 'Отримання коду від Discord…',
  'Scan a QR code with Discord on your phone.':
    'Відскануйте QR-код програмою Discord на телефоні.',
  'Discord login QR code': 'QR-код для входу в Discord',
  'Scan with Discord on your phone to log in here.':
    'Відскануйте програмою Discord на телефоні, щоб увійти тут.',
  'Open Discord on your phone': 'Відкрийте Discord на телефоні',
  'Go to Settings → Scan QR Code':
    'Перейдіть у Налаштування → Сканувати QR-код (Settings → Scan QR Code)',
  'Point your phone at this screen and confirm the login':
    'Наведіть телефон на цей екран і підтвердьте вхід',
  'Discord’s own checks, such as a code from your authenticator app or a captcha, appear in that window.':
    'Власні перевірки Discord, як-от код із програми автентифікації чи капча, з’являються в тому вікні.',
  'Log in with email or phone instead':
    'Натомість увійти за поштою чи телефоном',
  'The login did not finish.': 'Вхід не завершено.',
  'Opening Google’s login page…': 'Відкривається сторінка входу Google…',
  'Log in to Google in the window that opened.':
    'Увійдіть у Google у вікні, що відкрилося.',
  'On your Android phone, open Google Messages, tap your picture, then Device pairing, and choose your Google account':
    'На телефоні Android відкрийте Google Messages, торкніться свого зображення, потім «Підключення пристрою» (Device pairing) і виберіть свій обліковий запис Google',
  'Log in to that same account, and no other, in the window':
    'Увійдіть у вікні саме в той обліковий запис і в жоден інший',
  'Google then opens its Messages page and checks that a person is there. If the window asks for it, click once on an empty place in that page, and pair nothing in it':
    'Далі Google відкриє свою сторінку Messages і перевірить, що там людина. Якщо вікно про це попросить, клацніть один раз на порожньому місці тієї сторінки й нічого на ній не під’єднуйте',
  'Pick on your phone the emoji that appears here':
    'Виберіть на телефоні емодзі, який з’явиться тут',
  'You give your password to Google only. This app keeps the login, which opens your whole Google account, on this device. If Google says that this browser or app may not be secure, it does not allow the login here.':
    'Свій пароль ви вводите лише на сайті Google. Ця програма зберігає вхід, який відкриває весь ваш обліковий запис Google, на цьому пристрої. Якщо Google повідомляє, що цей браузер або програма може бути небезпечною, він не дозволяє вхід тут.',
  'If Google’s window is still open, click once on an empty place in its page. Google checks there that a person is logging in, and the window then closes by itself.':
    'Якщо вікно Google ще відкрите, клацніть один раз на порожньому місці його сторінки. Google перевіряє, що входить людина, після чого вікно закриється саме.',
  'Waiting for your phone…': 'Очікування телефону…',
  'Keep it on and connected, and open Google Messages on it.':
    'Тримайте його ввімкненим і під’єднаним до мережі та відкрийте на ньому Google Messages.',
  'If it is this same phone, wait here for the emoji first.':
    'Якщо це той самий телефон, спершу дочекайтеся тут емодзі.',
  'Open Google Messages on your phone and tap this emoji.':
    'Відкрийте Google Messages на телефоні й торкніться цього емодзі.',
  'If it is this same phone, remember the emoji, switch to Google Messages, tap it there, and come back here. You have five minutes.':
    'Якщо це той самий телефон, запам’ятайте емодзі, перейдіть у Google Messages, торкніться його там і поверніться сюди. У вас є п’ять хвилин.',
  'Your phone will list this app as a tablet, so Messages for web can stay open beside it. Not yet tried with a real phone.':
    'Телефон покаже цю програму як планшет, тож Messages для вебу може лишатися відкритим поряд. Зі справжнім телефоном це ще не перевірено.',
  'Your phone keeps one website connected at a time: Messages for web, or this app on another device. As a tablet, this app works beside it; that is not yet tried with a real phone.':
    'Телефон тримає під’єднаним лише один вебсайт: Messages для вебу або цю програму на іншому пристрої. Як планшет ця програма працює поряд із ним; зі справжнім телефоном це ще не перевірено.',
  'Log in as a tablet': 'Увійти як планшет',
  'Notifications on this phone': 'Сповіщення на цьому телефоні',
  'This phone shows no notifications of this account.':
    'Цей телефон не показує сповіщень цього облікового запису.',
  'This phone has no address for notifications yet. It comes from an app such as Sunup.':
    'Цей телефон ще не має адреси для сповіщень. Її дає програма на кшталт Sunup.',
  '{network} took this phone’s address: {when}.':
    '{network} має адресу цього телефону: {when}.',
  '{network} did not take this phone’s address: {why}.':
    '{network} не приймає адреси цього телефону: {why}.',
  '{network} is given this phone’s address when it connects next.':
    '{network} отримає адресу цього телефону під час наступного з’єднання.',
  'No push has come yet.': 'Жодного push-сповіщення ще не було.',
  'Last push: {when}.': 'Останнє push-сповіщення: {when}.',
  'Log in as a website': 'Увійти як вебсайт',
  'Log in as a website instead': 'Натомість увійти як вебсайт',
  'I also use Messages for web: log in as a tablet instead':
    'Я також користуюся Messages для вебу: увійти як планшет',
  'Use your email or phone and password. Continuing with Google, Microsoft or Apple does not work here.':
    'Скористайтеся поштою чи телефоном і паролем. Вхід через Google, Microsoft або Apple тут не працює.',
  'Use your email, phone or username and password. Continuing with Google or Apple does not work here.':
    'Скористайтеся поштою, телефоном чи іменем користувача й паролем. Вхід через Google або Apple тут не працює.',
  'Use a QR code, or your phone, email or username. Continuing with Google, Facebook or Apple does not work here.':
    'Скористайтеся QR-кодом або телефоном, поштою чи іменем користувача. Вхід через Google, Facebook або Apple тут не працює.',
  'Available in the desktop and Android apps':
    'Доступно в програмах для комп’ютера й Android',
  'The {network} login arrives with its client.':
    'Вхід у {network} з’явиться разом із його клієнтом.',
  Experimental: 'Експериментально',
  'Experimental: not yet tested with a real account':
    'Експериментально: ще не перевірено зі справжнім обліковим записом',
  'Other networks': 'Інші мережі',
  'Choose the network of the account.': 'Виберіть мережу облікового запису.',
  Networks: 'Мережі',

  // pasteLogin
  'TikTok’s key for sending is not in the cookies: it may refuse messages you send from here.':
    'Ключа TikTok для надсилання немає у файлах cookie: він може відхиляти повідомлення, надіслані звідси.',
  'Open discord.com in your browser, logged in':
    'Відкрийте discord.com у браузері, де ви ввійшли',
  'Press F12, choose Network, then open any chat in Discord':
    'Натисніть F12, виберіть Network, потім відкрийте будь-який чат у Discord',
  'Click the request called messages. Under Request Headers, copy the value of authorization':
    'Клацніть запит із назвою messages. У розділі Request Headers скопіюйте значення authorization',
  'Discord’s phone app does not show its token: copy it on a computer.':
    'Програма Discord для телефона не показує свого токена: скопіюйте його на комп’ютері.',
  'Open {host} in your browser, logged in':
    'Відкрийте {host} у браузері, де ви ввійшли',
  'Press F12, choose Network, then reload the page':
    'Натисніть F12, виберіть Network, потім перезавантажте сторінку',
  'Right-click the first request to {host} and choose Copy → Copy as cURL':
    'Клацніть правою кнопкою перший запит до {host} і виберіть Copy → Copy as cURL',
  'Phone browsers do not show this. Copy it on a computer, or use Firefox with a cookie extension you trust and export the site’s cookies as JSON.':
    'Браузери на телефоні цього не показують. Скопіюйте на комп’ютері або скористайтеся Firefox із розширенням для cookie, якому довіряєте, і експортуйте cookie сайту як JSON.',
  'Paste a session': 'Вставити сеанс',
  'Discord token': 'Токен Discord',
  'Cookies or copied request': 'Cookie або скопійований запит',
  'This gives full access to your account. Paste only your own.':
    'Це дає повний доступ до вашого облікового запису. Вставляйте лише власний.',
  'On a computer': 'На комп’ютері',
  'The site’s cookies as JSON or a Cookie header work too. Only what this app needs is kept.':
    'Cookie сайту у форматі JSON або заголовок Cookie теж підійдуть. Зберігається лише те, що потрібне цій програмі.',
  'On a phone': 'На телефоні',
  'That browser and this app then share one session. Do not log out there: it ends here too.':
    'Після цього браузер і ця програма користуватимуться одним сеансом. Не виходьте там: сеанс завершиться і тут.',
  'Log in on {site}’s page instead': 'Натомість увійти на сторінці {site}',

  // slackLogin
  'Slack gives your chats to an app you make in your own workspace. It takes a few minutes, once for each workspace and device.':
    'Slack надає ваші чати застосунку, який ви створюєте у власному робочому просторі. Це забирає кілька хвилин, один раз для кожного простору й пристрою.',
  'Make the app on Slack’s page': 'Створіть застосунок на сторінці Slack',
  ': choose your workspace, then Next and Create':
    ': виберіть свій робочий простір, потім Next і Create',
  'In Basic Information → App-Level Tokens, generate a token with the scope connections:write and copy it':
    'У Basic Information → App-Level Tokens створіть токен з областю доступу connections:write і скопіюйте його',
  'In Install App, install it to your workspace and copy the User OAuth Token':
    'У Install App установіть його у свій робочий простір і скопіюйте User OAuth Token',
  'User OAuth Token': 'User OAuth Token',
  'The keys open your Slack chats. They stay on this device: give them to nobody. Some workspaces need an administrator to approve the app.':
    'Ці ключі відкривають ваші чати Slack. Вони лишаються на цьому пристрої: нікому їх не давайте. У деяких робочих просторах застосунок має схвалити адміністратор.',

  // attachMenu
  'Photo or video': 'Фото або відео',
  Camera: 'Камера',
  File: 'Файл',
  Poll: 'Опитування',
  Location: 'Місце',
  Contact: 'Контакт',
  Attach: 'Прикріпити',
  'Close menu': 'Закрити меню',
  'Attach menu': 'Меню вкладень',

  // chatKey
  'The network did not say yet who this is. Try again.':
    'Мережа ще не повідомила, хто це. Спробуйте ще раз.',
  'The key as a picture': 'Ключ як зображення',
  'Waiting for the other person to come online: nothing can be sent before that, and there is no key yet.':
    'Очікування, поки інша людина з’явиться онлайн: до того нічого не можна надіслати, і ключа ще немає.',
  'This chat was ended: nothing more can be sent in it.':
    'Цей чат завершено: у ньому більше нічого не можна надіслати.',
  'The key as text': 'Ключ як текст',
  'Compare this with what the other person sees, face to face or in a call. When both are the same, nobody can read along.':
    'Порівняйте це з тим, що бачить інша людина, під час зустрічі або дзвінка. Якщо все збігається, ніхто сторонній не може вас читати.',
  'End the secret chat?': 'Завершити секретний чат?',
  'It ends for both of you and cannot be started again. A new one has a new key.':
    'Він завершиться для вас обох, і відновити його не можна. У нового буде новий ключ.',
  'End it': 'Завершити',
  'End secret chat': 'Завершити секретний чат',
  Encryption: 'Шифрування',
  'Close encryption': 'Закрити шифрування',
  'This chat with {name} is not encrypted end to end: the network can read it.':
    'Цей чат ({name}) не має наскрізного шифрування: мережа може його читати.',
  'A secret chat can be read only on this device and on theirs, and stays on this device: your other devices do not show it.':
    'Секретний чат можна читати лише на цьому пристрої та на пристрої співрозмовника. Він лишається тут: інші ваші пристрої його не показують.',
  'Start secret chat': 'Почати секретний чат',

  // deletedView
  'Close deleted messages': 'Закрити видалені повідомлення',
  'Deleted messages': 'Видалені повідомлення',
  'Deleted messages that were seen here, kept on this device only.':
    'Видалені повідомлення, які тут бачили; вони зберігаються лише на цьому пристрої.',
  'Could not read the deleted messages':
    'Не вдалося прочитати видалені повідомлення',
  'No deleted messages kept for this chat':
    'Для цього чату немає збережених видалених повідомлень',
  'Clear deleted messages': 'Очистити видалені повідомлення',
  'Forget these deleted messages and their files on this device? This cannot be undone.':
    'Забути ці видалені повідомлення та їхні файли на цьому пристрої? Скасувати це не можна.',
  'Clearing…': 'Очищення…',

  // details
  'Close details': 'Закрити подробиці',
  'Message details': 'Подробиці повідомлення',
  'Copy {row}': 'Копіювати: {row}',
  Copy: 'Копіювати',
  'Asking Telegram…': 'Запит до Telegram…',
  'The timer of this message ran out; this is the copy kept here.':
    'Час цього повідомлення вийшов; це копія, збережена тут.',
  'This message was deleted; this is the copy kept here.':
    'Це повідомлення видалено; це копія, збережена тут.',
  'Copy link': 'Копіювати посилання',
  'Copy ID': 'Копіювати ID',

  // forward
  '{count} chats': {
    one: '{count} чат',
    few: '{count} чати',
    many: '{count} чатів',
    other: '{count} чату',
  },
  'Forwarded to {chats}': 'Переслано: {chats}',
  'Forwarded to {only}': 'Переслано: {only}',
  'Hide the sender': 'Приховати відправника',
  'Leave out captions': 'Без підписів',
  'Add a comment': 'Додати коментар',
  Comment: 'Коментар',
  'Forward to': 'Переслати',
  'Send to…': 'Надіслати…',
  'Forward {count} messages to…': {
    one: 'Переслати {count} повідомлення…',
    few: 'Переслати {count} повідомлення…',
    many: 'Переслати {count} повідомлень…',
    other: 'Переслати {count} повідомлення…',
  },
  'Forward to…': 'Переслати…',
  Search: 'Пошук',
  'Search chats to forward to': 'Пошук чатів для пересилання',
  'Pick {chat}': 'Вибрати: {chat}',
  'Forward to {chat}': 'Переслати: {chat}',
  'Select {chat}': 'Позначити: {chat}',
  'Forward to {chats}': 'Переслати: {chats}',
  'Sending…': 'Надсилання…',
  ' {at} of {all}': ' {at} з {all}',
  'Sending{count}…': 'Надсилання{count}…',
  'Getting the file{count}…': 'Отримання файлу{count}…',
  'Getting the file{count}… {percent}%': 'Отримання файлу{count}… {percent}%',
  '{failed} of {all} not sent. ': 'Не надіслано {failed} з {all}. ',
  Forwarding: 'Пересилання',
  Sent: 'Надіслано',
  'Try again: {chat}': 'Спробувати ще раз: {chat}',
  Retry: 'Повторити',

  // messageInfo
  '{size} B': '{size} Б',
  '{size} KB': '{size} КБ',
  '{size} MB': '{size} МБ',
  '{size} GB': '{size} ГБ',
  '{count} h': '{count} год',
  Edited: 'Відредаговано',
  yes: 'так',
  Deleted: 'Видалено',
  'in {network} · kept here': 'у {network} · збережено тут',
  'Message ID': 'ID повідомлення',
  'From##sender': 'Відправник',
  'Sender ID': 'ID відправника',
  Signed: 'Підпис',
  'Chat ID': 'ID чату',
  'Forwarded from': 'Переслано від',
  'Originally sent': 'Перше надсилання',
  Views: 'Перегляди',
  Forwards: 'Пересилання',
  Replies: 'Відповіді',
  'Self-destructs': 'Самознищення',
  'once viewed': 'після перегляду',
  '{time} after opening': '{time} після відкриття',
  'Auto-deletes in': 'Автовидалення через',
  'File name': 'Назва файлу',
  Size: 'Розмір',
  Type: 'Тип',
  Dimensions: 'Розміри',
  Duration: 'Тривалість',

  // overlays
  'Message menu': 'Меню повідомлення',
  React: 'Відреагувати',
  'Fewer reactions': 'Менше реакцій',
  'More reactions': 'Більше реакцій',
  'React {emoji}': 'Відреагувати {emoji}',
  Reactions: 'Реакції',
  Reply: 'Відповісти',
  'Quote and reply': 'Цитувати й відповісти',
  Edit: 'Редагувати',
  'Retract vote': 'Забрати голос',
  'Stop poll': 'Зупинити опитування',
  'Copy text': 'Копіювати текст',
  'Hide translation': 'Приховати переклад',
  Translate: 'Перекласти',
  'Save to device': 'Зберегти на пристрій',
  'Add to library': 'Додати до бібліотеки',
  'Add link to library': 'Додати посилання до бібліотеки',
  'Open full screen': 'Відкрити на весь екран',
  'View sticker pack': 'Переглянути набір стікерів',
  'Save GIF': 'Зберегти GIF',
  'Save sticker': 'Зберегти стікер',
  'Replace the file': 'Замінити файл',
  'Replace the photo or video': 'Замінити фото або відео',
  'Who read it': 'Хто прочитав',
  'Read by': 'Прочитали',
  Unpin: 'Відкріпити',
  Pin: 'Закріпити',
  'Remove star': 'Зняти зірку',
  Star: 'Позначити зіркою',
  Forward: 'Переслати',
  'Remind me': 'Нагадати',
  Keep: 'Залишити',
  'Start a thread': 'Почати гілку',
  Select: 'Вибрати',
  'Messages from {sender}': 'Повідомлення від {sender}',
  Details: 'Подробиці',
  Delete: 'Видалити',
  'Delete messages': 'Видалити повідомлення',
  'Delete message': 'Видалити повідомлення',
  'Delete {count} messages': {
    one: 'Видалити {count} повідомлення',
    few: 'Видалити {count} повідомлення',
    many: 'Видалити {count} повідомлень',
    other: 'Видалити {count} повідомлення',
  },
  '{network} deletes only your own messages.':
    '{network} видаляє лише ваші власні повідомлення.',
  'Are you sure you want to delete these messages?':
    'Справді видалити ці повідомлення?',
  'Are you sure you want to delete this message?':
    'Справді видалити це повідомлення?',
  'It came with another file, and {network} deletes only both together.':
    'Воно надійшло разом з іншим файлом, і {network} видаляє їх лише разом.',
  'It came with {count} other files, and {network} deletes only all of them together.':
    {
      one: 'Воно надійшло разом із {count} іншим файлом, і {network} видаляє їх лише разом.',
      few: 'Воно надійшло разом із {count} іншими файлами, і {network} видаляє їх лише разом.',
      many: 'Воно надійшло разом із {count} іншими файлами, і {network} видаляє їх лише разом.',
      other:
        'Воно надійшло разом із {count} іншого файлу, і {network} видаляє їх лише разом.',
    },
  'On {network} it goes for everyone.':
    'У {network} його буде видалено для всіх.',
  'They are deleted for you only.': 'Їх буде видалено лише для вас.',
  'It is deleted for you only.': 'Його буде видалено лише для вас.',
  'Also delete for {chat}': 'Видалити також для співрозмовника: {chat}',
  'Delete for everyone': 'Видалити для всіх',
  'Leave group': 'Вийти з групи',
  'Leave channel': 'Вийти з каналу',
  'Delete chat': 'Видалити чат',
  'Are you sure you want to leave {title}?': 'Справді вийти з «{title}»?',
  'Are you sure you want to delete all messages in Saved Messages?':
    'Справді видалити всі повідомлення у «Збережених повідомленнях»?',
  'Are you sure you want to delete the chat with {title}?':
    'Справді видалити чат «{title}»?',
  'Also delete for {title}': 'Видалити також для співрозмовника: {title}',
  'Are you sure you want to log out?': 'Справді вийти з облікового запису?',
  '{name} was added twice. Remove this login? The other one stays, with its chats.':
    '{name}: додано двічі. Прибрати цей вхід? Інший лишиться разом зі своїми чатами.',
  'Remove {name} from this app? Its chats here go with it.':
    'Прибрати {name} з цієї програми? Чати, що є тут, буде теж прибрано.',
  'Are you sure you want to log out of {name}?': 'Справді вийти з {name}?',
  'Removing…': 'Прибирання…',
  'Logging out…': 'Вихід…',
  'Move up': 'Перемістити вгору',
  'Move down': 'Перемістити вниз',
  Unarchive: 'Повернути з архіву',
  Archive: 'До архіву',
  Unmute: 'Увімкнути звук',
  Mute: 'Вимкнути звук',
  'Mark as read': 'Позначити прочитаним',
  'Mark as unread': 'Позначити непрочитаним',
  Unsnooze: 'Не відкладати',
  Snooze: 'Відкласти',
  Choose: 'Вибрати',
  'Chat actions': 'Дії з чатом',
  'Sticker {emoji}': 'Стікер {emoji}',
  Recent: 'Нещодавні',
  Emoji: 'Емодзі',
  'Emoji sections': 'Розділи емодзі',
  'Emoji and stickers': 'Емодзі та стікери',
  Stickers: 'Стікери',
  GIFs: 'GIF',
  'Sticker pack': 'Набір стікерів',
  'Loading stickers…': 'Завантаження стікерів…',
  'Remove {count} stickers': {
    one: 'Прибрати {count} стікер',
    few: 'Прибрати {count} стікери',
    many: 'Прибрати {count} стікерів',
    other: 'Прибрати {count} стікера',
  },
  'Add {count} stickers': {
    one: 'Додати {count} стікер',
    few: 'Додати {count} стікери',
    many: 'Додати {count} стікерів',
    other: 'Додати {count} стікера',
  },
  'Close settings': 'Закрити налаштування',
  'Ghost mode': 'Режим привида',
  'No read receipts, typing or online status while you read. Sending a message still shows you online, as Telegram requires.':
    'Поки ви читаєте, інші не бачать прочитання, набору тексту й статусу «онлайн». Надсилання повідомлення все одно показує вас онлайн, як вимагає Telegram.',
  'Streamer mode': 'Режим стримера',
  'Hides the app from screenshots and screen capture where the device allows it (the Android app).':
    'Приховує програму зі знімків і записів екрана там, де це дозволяє пристрій (програма для Android).',
  'Native notifications': 'Системні сповіщення',
  "Through Google's push service (FCM), as the official apps get them, for the networks that send it; the others keep using UnifiedPush (Sunup).":
    'Через службу push-сповіщень Google (FCM), як їх отримують офіційні програми, для мереж, які ними користуються; решта й далі працює через UnifiedPush (Sunup).',
  'Stay connected to WhatsApp': 'Лишатися на зв’язку з WhatsApp',
  'WhatsApp sends this app no pushes, so the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet. Off, it looks about every 15 minutes.':
    'WhatsApp не надсилає цій програмі push-сповіщень, тож вона сама лишається на зв’язку, коли закрита, і показує нові повідомлення. Скільки це забирає заряду, ще не виміряно. Якщо вимкнути, вона перевірятиме приблизно кожні 15 хвилин.',
  'Stay connected to Messenger': 'Лишатися на зв’язку з Messenger',
  'Messenger sends this app no notifications for encrypted chats, and most of its chats are. While this is off and the app is closed, you hear of a message there only when you open the app. On, the app stays connected by itself while it is closed and shows new messages. What that costs in battery is not measured yet.':
    'Messenger не надсилає цій програмі сповіщень про зашифровані чати, а таких у ньому більшість. Поки це вимкнено й програму закрито, про повідомлення в них ви дізнаєтеся, лише коли відкриєте програму. Якщо ввімкнути, вона сама лишатиметься на зв’язку, коли закрита, і показуватиме нові повідомлення. Скільки це забирає заряду, ще не виміряно.',
  Notifications: 'Сповіщення',
  'Shows new messages while this site is closed. The browser asks for permission first.':
    'Показує нові повідомлення, поки цей сайт закрито. Спершу браузер попросить дозволу.',
  'Download all chats in the background': 'Завантажувати всі чати у фоні',
  "Keeps every chat's messages on this device, a chat at a time and slowly. Nothing is marked as read.":
    'Зберігає повідомлення всіх чатів на цьому пристрої, повільно й по одному чату. Нічого не позначається прочитаним.',
  'Background download': 'Завантаження у фоні',
  'Starting…': 'Початок…',
  '{done} of {count} chats': {
    one: '{done} з {count} чату',
    few: '{done} з {count} чатів',
    many: '{done} з {count} чатів',
    other: '{done} з {count} чату',
  },
  'All {count} chats downloaded': {
    one: 'Завантажено {count} чат',
    few: 'Завантажено всі {count} чати',
    many: 'Завантажено всі {count} чатів',
    other: 'Завантажено всі {count} чату',
  },
  'Downloaded {count}': 'Завантажено {count}',
  'Downloaded {count} · waiting {wait} s, as Telegram asked':
    'Завантажено {count} · очікування {wait} с, як просить Telegram',
  'Downloaded {count} · {current}': 'Завантажено {count} · {current}',
  'Loading messages… {loaded} of about {total}':
    'Завантаження повідомлень… {loaded} з приблизно {total}',
  'Loading messages… {loaded}': 'Завантаження повідомлень… {loaded}',
  'Going to the first message': 'Перехід до першого повідомлення',
  'Messages loaded': 'Завантажені повідомлення',
  'Telegram asked to wait {wait} s before more.':
    'Telegram просить зачекати {wait} с, перш ніж продовжити.',
  Connection: 'З’єднання',
  'Edit message': 'Редагування повідомлення',
  'Reply to yourself': 'Відповідь собі',
  'Reply to {name}': 'Відповідь: {name}',
  Replying: 'Відповідь',
  Editing: 'Редагування',
  'Reply options': 'Параметри відповіді',
  'Cancel reply': 'Скасувати відповідь',
  'Cancel editing': 'Скасувати редагування',
  Photo: 'Фото',
  Video: 'Відео',
  '{emoji} Sticker': 'Стікер {emoji}',
  'Voice message': 'Голосове повідомлення',
  'Video message': 'Відеоповідомлення',
  Audio: 'Аудіо',
  'Press Enter': 'Натисніть Enter',
  'Searching…': 'Пошук…',
  'Could not search': 'Не вдалося виконати пошук',
  'No results': 'Немає результатів',
  'No results on this device': 'На цьому пристрої немає результатів',
  '{at} of {all}': '{at} з {all}',
  'Search members': 'Пошук учасників',
  'Search this chat': 'Пошук у цьому чаті',
  'Search on this device': 'Пошук на цьому пристрої',
  'Search messages': 'Пошук повідомлень',
  'Go to a day': 'Перейти до дня',
  'More search options': 'Інші параметри пошуку',
  'Older result': 'Старіший результат',
  'Newer result': 'Новіший результат',
  'Close search': 'Закрити пошук',
  'Selected messages': 'Вибрані повідомлення',
  'Cancel selection': 'Скасувати вибір',
  'Forward selected': 'Переслати вибрані',
  'Delete selected': 'Видалити вибрані',

  // pins
  'Pinned message': 'Закріплене повідомлення',
  'Pinned message #{number}': 'Закріплене повідомлення № {number}',
  'Earlier pinned message': 'Раніше закріплене повідомлення',
  'All pinned messages': 'Усі закріплені повідомлення',
  'Pin this message?': 'Закріпити це повідомлення?',
  'Notify everyone here': 'Сповістити всіх тут',
  'Unpin all messages?': 'Відкріпити всі повідомлення?',
  'They stay in the chat, for everyone.': 'Вони лишаться в чаті для всіх.',
  'Unpin all': 'Відкріпити всі',
  'Pinned messages': 'Закріплені повідомлення',
  You: 'Ви',

  // shareIn
  'This home screen takes no icons from apps':
    'Цей головний екран не приймає значків від програм',
  'Send what was shared to': 'Кому надіслати те, чим поділилися',
  'Send {files} to…': 'Надіслати {files}…',
  '{files} could not be read.': 'Не вдалося прочитати: {files}.',
  'Search chats to send to': 'Пошук чатів для надсилання',
  'Send to {chat}': 'Надіслати: {chat}',
  'Add to home screen': 'Додати на головний екран',
  'Send a contact to…': 'Надіслати контакт…',
  'Send to {chats}': 'Надіслати: {chats}',
  'Sending to {chats}': 'Надсилання: {chats}',
  'Not sent to {chats}: such files are not taken there':
    'Не надіслано: {chats}. Там не приймають таких файлів',
  'Send its picture too': 'Надіслати і зображення',
  'Only the first {files} are taken; {over} more were shared.':
    'Узято лише перші {files}; ще {over} не ввійшло.',

  // incoming
  'Getting {files}…': 'Отримання: {files}…',
  'It takes long: the file may have to come from the internet first.':
    'Це триває довго: можливо, файл спершу має надійти з інтернету.',

  // photoApps
  'More apps': 'Інші програми',
  'Picked files': 'Вибрані файли',
  'This app could not be opened': 'Не вдалося відкрити цю програму',
  'Only the first {files} are taken; {over} more were picked.':
    'Узято лише перші {files}; вибрано ще {over}.',
  '{files} could not be fetched. Check the connection and try again.':
    'Не вдалося отримати: {files}. Перевірте з’єднання та спробуйте ще раз.',
  'Go on with {files}': 'Продовжити: {files}',

  // shareTargets
  Off: 'Вимкнено',
  Chosen: 'Вибрані',
  'Chats in the share menu': 'Чати в меню «Поділитися»',
  'Android and its home screen then have the names and pictures of these chats.':
    'Тоді Android і його головний екран матимуть назви та зображення цих чатів.',
  'None are there now: streamer mode or the app lock hides the names of chats.':
    'Зараз там немає жодного: режим стримера або блокування програми приховує назви чатів.',
  'Move {chat} up': 'Перемістити вище: {chat}',
  'Remove {chat}': 'Прибрати: {chat}',

  // spam
  'Report spam': 'Поскаржитися на спам',
  'Block and report': 'Заблокувати й поскаржитися',
  'The group goes to “Spam” in the account’s settings. You stay in it.':
    'Група потрапить до «Спаму» в налаштуваннях облікового запису. Ви лишитеся в ній.',
  'They cannot write to you any more. The chat goes to “Spam” in the account’s settings.':
    'Вам більше не зможуть писати. Чат потрапить до «Спаму» в налаштуваннях облікового запису.',
  'Its latest messages go to {network} for review, and may go to your carrier, which may charge for that. A report cannot be taken back.':
    'Останні повідомлення буде надіслано до {network} на перевірку, а можливо, і вашому оператору, який може стягнути за це плату. Скаргу не можна відкликати.',
  'Its latest messages go to {network} for review. A report cannot be taken back.':
    'Останні повідомлення буде надіслано до {network} на перевірку. Скаргу не можна відкликати.',
  'Report {name}?': 'Поскаржитися: {name}?',
  'Block and report {name}?': 'Заблокувати й поскаржитися: {name}?',

  // speech
  Assamese: 'Асамська',
  Bashkir: 'Башкирська',
  Belarusian: 'Білоруська',
  Bosnian: 'Боснійська',
  Kurdish: 'Курдська',
  Odia: 'Орія',
  Tajik: 'Таджицька',
  Turkmen: 'Туркменська',
  Tatar: 'Татарська',
  Cantonese: 'Кантонська',
  Latin: 'Латиниця',
  Cyrillic: 'Кирилиця',
  'None left for this account now.':
    'Для цього облікового запису більше не лишилося.',
  '{left} left.': 'Лишилося {left}.',
  '{left} left, of up to {length} each.': 'Лишилося {left}, кожне до {length}.',

  // formatting
  Bold: 'Жирний',
  Italic: 'Курсив',
  Underline: 'Підкреслений',
  Strikethrough: 'Закреслений',
  Monospace: 'Моноширинний',
  Spoiler: 'Прихований текст',
  Quote: 'Цитата',
  Link: 'Посилання',
  Formatting: 'Форматування',
  'Link address': 'Адреса посилання',
  'Add link': 'Додати посилання',
  'Cancel the link': 'Скасувати посилання',

  // later
  'In 1 hour': 'Через годину',
  'This evening': 'Сьогодні ввечері',
  'Tomorrow morning': 'Завтра вранці',
  'Next week': 'Наступного тижня',
  Chat: 'Чат',
  'Goes {at}, if the app is running then':
    'Буде надіслано {at}, якщо програма тоді працюватиме',
  'Reminder set for {at}': 'Нагадування встановлено: {at}',
  '{title} is muted until {at}': '«{title}» без звуку; звук повернеться {at}',
  'Mute until': 'Вимкнути звук до',
  '{title} is silent until then.': 'До того часу «{title}» мовчить.',
  '{title} is snoozed until a new message':
    '«{title}» відкладено до нового повідомлення',
  '{title} is snoozed until {at}, or a new message':
    '«{title}» відкладено; повернеться {at} або з новим повідомленням',
  '{chat} is not in your chats now': 'Зараз серед ваших чатів немає «{chat}»',
  '{title} is back in your chats': '«{title}» знову серед ваших чатів',
  'Snooze chat': 'Відкласти чат',
  'Send later': 'Надіслати пізніше',
  '{title} leaves the chat list until then, or until a new message.':
    '«{title}» зникне зі списку чатів до того часу або до нового повідомлення.',
  '{network} cannot schedule this, so the app sends it itself: it has to be running and connected at that time.':
    '{network} не вміє цього планувати, тож програма надішле це сама: тоді вона має працювати й бути на зв’язку.',
  'About {chat}. Kept on this device only.':
    'Про чат «{chat}». Зберігається лише на цьому пристрої.',
  'About a message in {chat}. Kept on this device only.':
    'Про повідомлення в чаті «{chat}». Зберігається лише на цьому пристрої.',
  'Until a new message': 'До нового повідомлення',
  Date: 'Дата',
  Time: 'Час',
  'Send then': 'Надіслати тоді',
  'Set reminder': 'Установити нагадування',
  'A message was not sent': 'Повідомлення не надіслано',
  '{count} messages were not sent': {
    one: 'Не надіслано {count} повідомлення',
    few: 'Не надіслано {count} повідомлення',
    many: 'Не надіслано {count} повідомлень',
    other: 'Не надіслано {count} повідомлення',
  },
  'Reminder due': 'Настав час нагадування',
  '{count} reminders due': {
    one: '{count} нагадування на часі',
    few: '{count} нагадування на часі',
    many: '{count} нагадувань на часі',
    other: '{count} нагадування на часі',
  },
  'Reminders due': 'Настав час нагадувань',
  'Reminders and snoozed chats': 'Нагадування й відкладені чати',
  Reminders: 'Нагадування',
  'None. Choose Remind me in the menu of a message or a chat.':
    'Немає. Виберіть «Нагадати» в меню повідомлення або чату.',
  'Due {when}': 'Настав час: {when}',
  Done: 'Готово',
  'Cancel reminder': 'Скасувати нагадування',
  'Messages to send': 'Повідомлення до надсилання',
  'To send: {chat}': 'Надіслати: {chat}',
  'Being sent': 'Надсилається',
  '{when}, if the app is running': '{when}, якщо програма працюватиме',
  'Send now': 'Надіслати зараз',
  'Snoozed chats': 'Відкладені чати',
  'None. Choose Snooze in the menu of a chat.':
    'Немає. Виберіть «Відкласти» в меню чату.',
  'Snoozed: {chat}': 'Відкладено: {chat}',
  'Until {at}, or a new message': 'Повернеться {at} або з новим повідомленням',
  'Shows new messages, but not those of muted and snoozed chats or of the chat you are reading.':
    'Показує нові повідомлення, крім тих, що в чатах без звуку, у відкладених чатах і в чаті, який ви читаєте.',
  'Keep running when closed': 'Працювати після закриття',
  'This computer': 'Цей комп’ютер',
  'Closing the window hides it; the tray icon opens it again, or quits.':
    'Закриття вікна лише ховає його; значок у лотку відкриває його знову або завершує програму.',
  'This desktop shows no tray icons, so closing the window quits.':
    'Ця стільниця не показує значків у лотку, тож закриття вікна завершує програму.',
  'Open at login': 'Відкривати під час входу',

  // recordButton
  'Hold to record audio. Click to switch to video.':
    'Утримуйте, щоб записати аудіо. Клацніть, щоб перейти до відео.',
  'Hold to record video. Click to switch to audio.':
    'Утримуйте, щоб записати відео. Клацніть, щоб перейти до аудіо.',

  // replying
  'Choose the part of the message to answer. With nothing chosen, the whole message is answered.':
    'Виберіть частину повідомлення, на яку відповідаєте. Якщо нічого не вибрати, це буде відповідь на все повідомлення.',
  'Message to quote from': 'Повідомлення для цитування',
  'Reply in another chat': 'Відповісти в іншому чаті',
  'Search chats to reply in': 'Пошук чатів для відповіді',
  'Reply in {chat}': 'Відповісти в чаті: {chat}',
  'Quote a part': 'Цитувати частину',

  // schedule
  'Message scheduled {at}': 'Повідомлення заплановано: {at}',
  'The message will be sent when the user is online':
    'Повідомлення буде надіслано, коли користувач з’явиться онлайн',
  'Could not schedule a message: {error}.':
    'Не вдалося запланувати повідомлення: {error}.',
  'Telegram refused it': 'Telegram відмовив',
  'Send options': 'Параметри надсилання',
  'Send with an effect': 'Надіслати з ефектом',
  'Send with effect {emoji}': 'Надіслати з ефектом {emoji}',
  'Send without sound': 'Надіслати без звуку',
  'Schedule message': 'Запланувати повідомлення',
  'Send when online': 'Надіслати, коли з’явиться онлайн',
  'Reschedule message': 'Перенести повідомлення',
  Reschedule: 'Перенести',
  'Scheduled messages': 'Заплановані повідомлення',
  'Loading scheduled messages…': 'Завантаження запланованих повідомлень…',
  'Could not load scheduled messages':
    'Не вдалося завантажити заплановані повідомлення',
  'No scheduled messages here yet': 'Тут ще немає запланованих повідомлень',
  'Scheduled message: {text}': 'Заплановане повідомлення: {text}',
  'Scheduling…': 'Планування…',

  // sendHow
  'Keep in the chat': 'Лишити в чаті',
  'View once': 'Один перегляд',
  '{count} seconds after opening': {
    one: 'Через {count} секунду після відкриття',
    few: 'Через {count} секунди після відкриття',
    many: 'Через {count} секунд після відкриття',
    other: 'Через {count} секунди після відкриття',
  },

  // sendOptions
  'Choose a date and a time': 'Виберіть дату й час',
  'Choose a time in the future': 'Виберіть час у майбутньому',
  'Choose a time within a year': 'Виберіть час у межах року',
  'tomorrow at {time}': 'завтра о {time}',
  'on {day} at {time}': '{day} о {time}',
  'When online': 'Коли з’явиться онлайн',
  Schedule: 'Запланувати',
  'Send {at}': 'Надіслати {at}',

  // suggest
  'People to mention': 'Кого згадати',
  'Quick replies': 'Швидкі відповіді',

  // unsentTexts
  'The app closed before your messages to {chats} were scheduled. They are back in the message field.':
    'Програма закрилася, перш ніж ваші повідомлення було заплановано. Чати: {chats}. Вони знову в полі повідомлення.',
  'The app closed before your messages to {chats} were sent. They are back in the message field.':
    'Програма закрилася, перш ніж ваші повідомлення було надіслано. Чати: {chats}. Вони знову в полі повідомлення.',
  'The app closed as your messages to {chats} were being scheduled: look whether they went. They are back in the message field.':
    'Програма закрилася, коли ваші повідомлення планувалися: перевірте, чи їх заплановано. Чати: {chats}. Вони знову в полі повідомлення.',
  'The app closed as your messages to {chats} were being sent: look whether they went. They are back in the message field.':
    'Програма закрилася, коли ваші повідомлення надсилалися: перевірте, чи їх надіслано. Чати: {chats}. Вони знову в полі повідомлення.',
  'The app closed before your message to {chats} was scheduled. It is back in the message field.':
    'Програма закрилася, перш ніж ваше повідомлення було заплановано. Чат: {chats}. Воно знову в полі повідомлення.',
  'The app closed before your message to {chats} was sent. It is back in the message field.':
    'Програма закрилася, перш ніж ваше повідомлення було надіслано. Чат: {chats}. Воно знову в полі повідомлення.',
  'The app closed as your message to {chats} was being scheduled: look whether it went. It is back in the message field.':
    'Програма закрилася, коли ваше повідомлення планувалося: перевірте, чи його заплановано. Чат: {chats}. Воно знову в полі повідомлення.',
  'The app closed as your message to {chats} was being sent: look whether it went. It is back in the message field.':
    'Програма закрилася, коли ваше повідомлення надсилалося: перевірте, чи його надіслано. Чат: {chats}. Воно знову в полі повідомлення.',

  // videoRecorder
  'Allow the camera and microphone to record a video message.':
    'Щоб записати відеоповідомлення, дозвольте доступ до камери та мікрофона.',
  'No camera to record a video message with.':
    'Немає камери, щоб записати відеоповідомлення.',
  'Could not record a video message here.':
    'Тут не вдалося записати відеоповідомлення.',
  'The camera stopped.': 'Камера зупинилася.',

  // voiceRecorder
  'Could not finish the recording.': 'Не вдалося завершити запис.',
  'Allow the microphone to record a voice message.':
    'Щоб записати голосове повідомлення, дозвольте доступ до мікрофона.',
  'No microphone to record with.': 'Немає мікрофона для запису.',

  // writing
  'Text messages are not allowed here':
    'Текстові повідомлення тут не дозволено',
  'Photos are not allowed here': 'Фото тут не дозволено',
  'Videos are not allowed here': 'Відео тут не дозволено',
  'Files are not allowed here': 'Файли тут не дозволено',
  'Music is not allowed here': 'Музику тут не дозволено',
  'Voice messages are not allowed here':
    'Голосові повідомлення тут не дозволено',
  'Video messages are not allowed here': 'Відеоповідомлення тут не дозволено',
  'Stickers and GIFs are not allowed here': 'Стікери та GIF тут не дозволено',
  'Polls are not allowed here': 'Опитування тут не дозволено',
  'Link previews are not allowed here':
    'Попередній перегляд посилань тут не дозволено',
  'Adding people is not allowed here': 'Додавати людей тут не дозволено',
  'Pinning is not allowed here': 'Закріплювати тут не дозволено',
  'Changing the group is not allowed here': 'Змінювати групу тут не дозволено',
  'New topics are not allowed here': 'Нові теми тут не дозволено',
  'Only admins can write here': 'Писати тут можуть лише адміністратори',
  'An admin has stopped you from writing here':
    'Адміністратор заборонив вам писати тут',
  'You are no longer in this group': 'Ви більше не в цій групі',
  'This topic is closed': 'Цю тему закрито',
  'You blocked this person': 'Ви заблокували цю людину',
  'This account was deleted': 'Цей обліковий запис видалено',
  'This person takes messages only from their contacts':
    'Ця людина приймає повідомлення лише від своїх контактів',
  'Slow mode is on: one message at a time':
    'Увімкнено повільний режим: по одному повідомленню',
  'Slow mode: the next message can go in {time}':
    'Повільний режим: наступне повідомлення можна надіслати через {time}',

  // addressBookState
  'No new contacts: they were all here already':
    'Нових контактів немає: усі вже були тут',
  '{count} contacts added': {
    one: 'Додано {count} контакт',
    few: 'Додано {count} контакти',
    many: 'Додано {count} контактів',
    other: 'Додано {count} контакту',
  },

  // addressBookView
  'The file could not be read.': 'Не вдалося прочитати файл.',
  '{member} has no chat on this account.':
    '{member}: у цьому обліковому записі немає чату.',
  "Contacts access is off for this app. Allow it in Android's settings to import the phone's contacts.":
    'Програмі заборонено доступ до контактів. Дозвольте його в налаштуваннях Android, щоб імпортувати контакти телефона.',
  '{member} has no chat here yet.': '{member}: тут ще немає чату.',
  '{member} on {network}': '{member} у {network}',
  'Open {member}': 'Відкрити: {member}',
  'The same number': 'Той самий номер',
  'The same email address': 'Та сама електронна адреса',
  'Not the same': 'Це різні люди',
  Join: 'Об’єднати',
  'Contact: {name}': 'Контакт: {name}',
  'Import contacts from a file': 'Імпортувати контакти з файлу',
  'Save the contacts to a file': 'Зберегти контакти у файл',
  'The file has the names, numbers, addresses and private notes of everyone in your contacts, and it is not locked. Keep it where only you can read it. Another device takes it in with Import.':
    'У файлі імена, номери, адреси й приватні нотатки всіх ваших контактів, і він не захищений. Зберігайте його там, де прочитати його можете лише ви. Інший пристрій прийме його через імпорт.',
  'The contacts are saved: {where}': 'Контакти збережено: {where}',
  'Photos, files and links': 'Фото, файли й посилання',
  'Show all {count}': 'Показати всі: {count}',
  'Read phone contacts again': 'Прочитати контакти телефона знову',
  'Import phone contacts': 'Імпортувати контакти телефона',
  'Maybe the same person': 'Можливо, це одна людина',
  'Nobody by that name': 'Нікого з таким ім’ям',
  'Search contacts': 'Пошук контактів',
  "Off. On, your contacts' numbers go to {name} to see who is on it.":
    'Вимкнено. Якщо ввімкнути, номери ваших контактів буде передано в {name}, щоб дізнатися, хто там є.',
  '{network} could not be asked: {error}':
    'Не вдалося запитати {network}: {error}',
  "Your contacts' numbers go to {network}. {count} contacts are on it.": {
    one: 'Номери ваших контактів передаються в {network}. Там є {count} контакт.',
    few: 'Номери ваших контактів передаються в {network}. Там є {count} контакти.',
    many: 'Номери ваших контактів передаються в {network}. Там є {count} контактів.',
    other:
      'Номери ваших контактів передаються в {network}. Там є {count} контакту.',
  },
  '{count} contacts on this device': {
    one: '{count} контакт на цьому пристрої',
    few: '{count} контакти на цьому пристрої',
    many: '{count} контактів на цьому пристрої',
    other: '{count} контакту на цьому пристрої',
  },
  'From the phone: {phone}. From files: {files}. They are sent nowhere unless a switch below is on.':
    'З телефона: {phone}. З файлів: {files}. Їх нікуди не надсилають, доки не ввімкнено перемикач нижче.',
  'From the phone: {phone}. From accounts: {accounts}. From files: {files}. They are sent nowhere unless a switch below is on.':
    'З телефона: {phone}. З облікових записів: {accounts}. З файлів: {files}. Їх нікуди не надсилають, доки не ввімкнено перемикач нижче.',
  'Forget phone contacts': 'Забути контакти телефона',
  'Forget imported files': 'Забути імпортовані файли',
  'Contacts of {account}': 'Контакти облікового запису {account}',
  'The contacts of its phone are here too, and change as they change there.':
    'Контакти його телефона теж є тут і змінюються разом із ним.',
  'Off. On, the contacts of its phone are kept on this device too.':
    'Вимкнено. Якщо ввімкнути, контакти його телефона теж зберігатимуться на цьому пристрої.',
  'Find contacts on networks': 'Пошук контактів у мережах',
  'None of your accounts’ networks can look for contacts.':
    'Жодна з мереж ваших облікових записів не вміє шукати контакти.',
  'Find contacts on {account}': 'Шукати контакти через {account}',
  'One row per person': 'Один рядок на людину',

  // contactConnect
  'With {name}': 'Разом із: {name}',
  'Similar names': 'Схожі імена',
  'Connect {name}, {where}': 'Під’єднати: {name}, {where}',
  'Connect an account to {name}':
    'Під’єднати обліковий запис до контакту {name}',
  'Whose account is this?': 'Чий це обліковий запис?',
  'Search people': 'Пошук людей',
  'Profile on {network}': 'Профіль у {network}',
  'Their accounts': 'Облікові записи цієї людини',
  'Contact page': 'Сторінка контакту',
  'Connect to contact': 'Під’єднати до контакту',

  // contactParts
  'you as {account}': 'ви як {account}',

  // contactsPage
  'Copy or share': 'Копіювати чи поділитися',
  'Send as contact card': 'Надіслати як контакт',
  'Edit your name and photo': 'Ваше ім’я та фото',
  Me: 'Я',
  Letters: 'Літери',
  'Go to {letter}': 'Перейти до {letter}',
  '{count} possible matches': {
    one: '{count} можливий збіг',
    few: '{count} можливі збіги',
    many: '{count} можливих збігів',
    other: '{count} можливого збігу',
  },
  'Nobody yet. The people you write with show here, and the contacts you make or import.':
    'Ще нікого немає. Тут будуть люди, з якими ви листуєтеся, і контакти, які ви створите чи імпортуєте.',
  'New contact': 'Новий контакт',
  'Close contacts': 'Закрити контакти',
  'Connected by the same number': 'Під’єднано за однаковим номером',
  'Connected by the same email address':
    'Під’єднано за однаковою електронною адресою',
  'Connected by name': 'Під’єднано за іменем',
  'Connected by username': 'Під’єднано за іменем користувача',
  'A similar name': 'Схоже ім’я',
  'A similar username': 'Схоже ім’я користувача',
  'Write on {network}': 'Написати в {network}',
  'Call##verb': 'Набрати',
  'Call {number}': 'Зателефонувати на {number}',
  'Edit the contact': 'Редагувати контакт',
  'Disconnect {network}': 'Від’єднати {network}',
  'Connect an account': 'Під’єднати обліковий запис',
  'Added here': 'Додано тут',
  'From the phone': 'З телефона',
  'From an account’s phone': 'З телефона облікового запису',
  'From a file': 'З файлу',
  'Copy {value}': 'Копіювати {value}',
  'Numbers and addresses': 'Номери й адреси',
  'In the phone’s contacts': 'У контактах телефона',
  'In the contacts of an account’s phone':
    'У контактах телефона облікового запису',
  'From an imported file': 'З імпортованого файлу',
  'Contact entries': 'Записи контакту',
  'Disconnect the entry {name}': 'Від’єднати запис {name}',
  'Open the contact {name}': 'Відкрити контакт {name}',
  'Connect##people': 'Під’єднати',
  'Private note': 'Приватна нотатка',
  'Only on this device. Nobody else sees it.':
    'Лише на цьому пристрої. Більше ніхто її не бачить.',
  'The change is kept here. The phone’s own contact was not changed: this app may not write to the phone’s contacts.':
    'Зміну збережено тут. Контакт у самому телефоні не змінено: програмі не дозволено записувати в контакти телефона.',
  'The change is kept here. The phone’s own contact was not changed: Android does not show it to this app.':
    'Зміну збережено тут. Контакт у самому телефоні не змінено: Android не показує його цій програмі.',
  'The change is kept here. The phone’s own contact was not changed: the phone did not take it.':
    'Зміну збережено тут. Контакт у самому телефоні не змінено: телефон її не прийняв.',
  'The phone did not delete its contact.': 'Телефон не видалив свій контакт.',
  'Delete the contact': 'Видалити контакт',
  'No more possible matches': 'Можливих збігів більше немає',
  'Possible matches': 'Можливі збіги',
  'Connecting is kept on this device and can be undone. Nobody is told.':
    'З’єднання зберігаються на цьому пристрої, і їх можна скасувати. Нікого про це не сповіщають.',
  'This contact is no longer here.': 'Цього контакту тут більше немає.',
  'Choose somebody to see their contact page':
    'Виберіть людину, щоб побачити сторінку контакту',
  'Photo from {network}': 'Фото з {network}',
  'Add a number': 'Додати номер',
  'Take the number off': 'Прибрати номер',
  'Email address': 'Електронна адреса',
  'Add an address': 'Додати адресу',
  'Take the address off': 'Прибрати адресу',
  'Save to the phone’s contacts too': 'Зберегти й у контактах телефона',
  'What you change here is changed in the phone’s own contact too.':
    'Те, що ви зміните тут, зміниться й у контакті самого телефона.',
  'Delete {name} from the phone’s contacts? Every app loses the contact.':
    'Видалити {name} з контактів телефона? Контакт зникне в усіх програмах.',
  'Delete the contact {name}? The name, the note and the connections kept here go. The chats stay.':
    'Видалити контакт {name}? Ім’я, нотатку та з’єднання, збережені тут, буде видалено. Чати залишаться.',
  'Delete from the phone': 'Видалити з телефона',
  'Delete here and from the phone': 'Видалити тут і з телефона',
  'Delete here only': 'Видалити лише тут',

  // addressBookView
  'Connected##people': 'Під’єднано',
  'Disconnected##people': 'Від’єднано',
  'Kept as different people': 'Залишено як різних людей',
  'Chats with a person whose accounts are connected show as one row, with their networks to switch between in the chat.':
    'Чати з людиною, чиї облікові записи під’єднано, показано одним рядком; мережу можна перемкнути в чаті.',

  // myCardView
  'Me, {name}': 'Я, {name}',
  '{count} accounts': {
    one: '{count} обліковий запис',
    few: '{count} облікові записи',
    many: '{count} облікових записів',
    other: '{count} облікового запису',
  },
  '{network} tells no username and no number.':
    '{network} не повідомляє ні імені користувача, ні номера.',
  'My accounts': 'Мої облікові записи',
  'Tap a username or a number to copy it.':
    'Торкніться імені користувача чи номера, щоб скопіювати.',
  'Kept from your own contact': 'Збережено з вашого власного контакту',
  'Only what is ticked goes in.': 'Буде лише те, що позначено.',
  'Only what is ticked goes in. Usernames go as text beside the contact.':
    'Буде лише те, що позначено. Імена користувача надсилаються текстом поруч із контактом.',
  'What goes in': 'Що ввійде',
  'Share…': 'Поділитися…',
  'Save as a file': 'Зберегти як файл',
  'Send in a chat…': 'Надіслати в чат…',

  // shareOut
  'It could not be shared': 'Не вдалося поділитися',

  // aside
  Topic: 'Тема',
  'Kept. It is in Mentions and kept messages.':
    'Залишено. Воно у «Згадках і залишеному».',

  // asideView
  'All messages': 'Усі повідомлення',
  'Only mentions of me': 'Лише згадки про мене',
  Nothing: 'Нічого',
  Online: 'У мережі',
  Away: 'Немає на місці',
  'Do not disturb': 'Не турбувати',
  'The network tells you of nothing.': 'Мережа ні про що вас не сповіщає.',
  Hidden: 'Невидимий режим',
  'You are shown as offline.': 'Інші бачать, що ви не в мережі.',
  Mentions: 'Згадки',
  'Nobody has mentioned you lately': 'Останнім часом вас ніхто не згадував',
  Kept: 'Залишені',
  'None. Choose Keep in the menu of a message.':
    'Немає. Виберіть «Залишити» в меню повідомлення.',
  'Tell me of': 'Сповіщати про',
  Muted: 'Без звуку',
  Account: 'Обліковий запис',
  'Take off this list': 'Прибрати з цього списку',
  'Saving…': 'Збереження…',
  'Others see it beside your name for a day.':
    'Інші бачать це біля вашого імені протягом доби.',
  'Shown as': 'Як вас видно',
  'Status text': 'Текст статусу',
  'A few words, seen by others': 'Кілька слів, які бачать інші',
  'Only you see it, on all your devices.':
    'Бачите лише ви, на всіх своїх пристроях.',
  Note: 'Нотатка',
  'What to remember about them': 'Що варто пам’ятати про цю людину',
  'Everyone there sees it. Empty: your usual name.':
    'Це бачать усі там. Якщо порожньо — ваше звичайне ім’я.',
  'Your name here': 'Ваше ім’я тут',
  'Your usual name': 'Ваше звичайне ім’я',
  'On now': 'Триває',
  '{count} interested': {
    one: 'Цікавляться: {count}',
    few: 'Цікавляться: {count}',
    many: 'Цікавляться: {count}',
    other: 'Цікавляться: {count}',
  },
  'Not interested any more': 'Більше не цікаво',
  Interested: 'Цікаво',
  'Name of the event': 'Назва події',
  Starts: 'Початок',
  'Start date': 'Дата початку',
  'Start time': 'Час початку',
  'Ends (may be empty)': 'Кінець (необов’язково)',
  'End date': 'Дата завершення',
  'End time': 'Час завершення',
  'Where (may be empty)': 'Де (необов’язково)',
  'About the event': 'Про подію',
  'About (may be empty)': 'Опис (необов’язково)',
  Create: 'Створити',
  'New event': 'Нова подія',
  'Nothing is planned': 'Нічого не заплановано',
  Events: 'Події',
  Announcements: 'Оголошення',
  '{count} members': {
    one: '{count} учасник',
    few: '{count} учасники',
    many: '{count} учасників',
    other: '{count} учасника',
  },
  'Open {chat}': 'Відкрити: {chat}',
  'Join {chat}': 'Приєднатися: {chat}',
  'Its groups stay, each on its own. The group for announcements goes away for everyone. This cannot be taken back.':
    'Її групи лишаться, кожна сама по собі. Група для оголошень зникне для всіх. Скасувати це не можна.',
  'End the community': 'Закрити спільноту',
  'Name of the group': 'Назва групи',
  'Name of the community': 'Назва спільноти',
  'About the community': 'Про спільноту',
  'This group is in no community': 'Ця група не належить до жодної спільноти',
  'This group is in no community. Its admins can put it into one.':
    'Ця група не належить до жодної спільноти. Її адміністратори можуть додати її до спільноти.',
  'New community with this group': 'Нова спільнота з цією групою',
  'Put into {community}': 'Додати до спільноти «{community}»',
  'Groups of the community': 'Групи спільноти',
  'New chat': 'Новий чат',
  'New group': 'Нова група',
  'Take this group out': 'Вилучити цю групу',
  'New community': 'Нова спільнота',
  'New group in the community': 'Нова група в спільноті',
  'New post': 'Новий допис',
  'No posts yet': 'Дописів ще немає',
  Posts: 'Дописи',
  Title: 'Заголовок',
  'Name of the thread': 'Назва гілки',
  Text: 'Текст',
  'First message (may be empty)': 'Перше повідомлення (необов’язково)',
  'Post##publish': 'Опублікувати',
  Start: 'Почати',
  'Mentions and kept messages': 'Згадки й залишене',
  'Status of {account}': 'Статус: {account}',
  'Note on {name}': 'Нотатка: {name}',
  'Your name in {chat}': 'Ваше ім’я в чаті «{chat}»',
  'New thread': 'Нова гілка',
  Community: 'Спільнота',

  // contactsView
  '{contact} is not on {network}': '{contact}: немає в {network}',
  'Message##write': 'Написати',
  'Send contact': 'Надіслати контакт',
  'From the phone…': 'З телефона…',
  'Loading contacts…': 'Завантаження контактів…',
  'No contacts here.': 'Тут немає контактів.',
  'No contact found.': 'Контакт не знайдено.',
  'Send {contact}?': 'Надіслати контакт «{contact}»?',
  Send: 'Надіслати',

  // join
  'Request sent': 'Запит надіслано',
  'Request to join': 'Подати запит на вступ',
  'Join channel': 'Приєднатися до каналу',
  'Join group': 'Приєднатися до групи',
  'Message requests, {count}': 'Запити на листування, {count}',
  'Message requests': 'Запити на листування',
  'Back to chats': 'Назад до чатів',
  Accept: 'Прийняти',
  'No message requests': 'Запитів на листування немає',
  '{count} subscribers': {
    one: '{count} підписник',
    few: '{count} підписники',
    many: '{count} підписників',
    other: '{count} підписника',
  },
  'Invite link': 'Посилання-запрошення',
  Channel: 'Канал',
  Group: 'Група',
  "The channel's admins must approve your request.":
    'Адміністратори каналу мають схвалити ваш запит.',
  "The group's admins must approve your request.":
    'Адміністратори групи мають схвалити ваш запит.',
  Open: 'Відкрити',
  'Joining…': 'Приєднання…',

  // membersView
  Members: 'Учасники',
  'Could not load the members': 'Не вдалося завантажити учасників',
  'No members': 'Учасників немає',

  // ownBio
  'Bio of {panel}': 'Про себе: {panel}',
  'Close bio': 'Закрити «Про себе»',
  'A few words about you': 'Кілька слів про себе',
  'Too long by {value}': 'Задовго на {value}',

  // people
  'The network gave an answer the page cannot read.':
    'Мережа дала відповідь, яку сторінка не може прочитати.',
  'Could not leave the group: {reason}': 'Не вдалося вийти з групи: {reason}',
  Add: 'Додати',
  'Cancel request': 'Скасувати запит',
  Decline: 'Відхилити',
  Follow: 'Підписатися',
  Unfollow: 'Відписатися',
  Block: 'Заблокувати',
  'Block {name}?': 'Заблокувати {name}?',
  'Remove {name}?': 'Прибрати {name}?',
  Friends: 'Друзі',
  Following: 'Ви підписані',
  'Asks to be friends': 'Хоче дружити',
  Blocked: 'Заблоковано',
  'Could not open the chat': 'Не вдалося відкрити чат',
  'The network did not do it': 'Мережа цього не зробила',

  // peopleView
  'Search on networks for “{query}”': 'Шукати «{query}» у мережах',
  'Where to search': 'Де шукати',
  'All networks': 'Усі мережі',
  'People on the networks': 'Люди в мережах',
  'People on {account}': 'Люди через {account}',
  'The search failed': 'Пошук не вдався',
  'Nobody found': 'Нікого не знайдено',
  'Friend requests': 'Запити в друзі',
  '{name} will not be able to write to you on {network}.':
    '{name} не зможе писати вам у {network}.',
  'You and {name} will no longer be connected on {network}.':
    'Ви й {name} більше не будете пов’язані в {network}.',
  'this person': 'ця людина',
  'Delete the request?': 'Видалити запит?',
  'The message from {name} goes from {network}, and they are not told.':
    'Повідомлення від {name} зникне з {network}, і людина про це не дізнається.',
  'Group name': 'Назва групи',
  'Add members': 'Додати учасників',
  'No private chats on this account yet':
    'У цьому обліковому записі ще немає приватних чатів',
  'You write to most': 'Найчастіше пишете',
  'Creating…': 'Створення…',

  // profileView
  'No saved messages from other chats':
    'Немає збережених повідомлень з інших чатів',
  'No messages saved from here': 'Звідси нічого не збережено',
  'No photos or videos here yet': 'Тут ще немає фото й відео',
  'No files here yet': 'Тут ще немає файлів',
  'No links here yet': 'Тут ще немає посилань',
  'No music here yet': 'Тут ще немає музики',
  'No voice messages here yet': 'Тут ще немає голосових повідомлень',
  'No GIFs here yet': 'Тут ще немає GIF',
  GIF: 'GIF',
  'Video {duration}': 'Відео {duration}',
  'Saved from {topic}': 'Збережено з «{topic}»',
  'Saved from': 'Збережено з',
  'Saved messages': 'Збережені повідомлення',
  'Link {link}': 'Посилання {link}',
  'Video message · {duration}': 'Відеоповідомлення · {duration}',
  'Could not load these': 'Не вдалося це завантажити',
  'Show in chat': 'Показати в чаті',
  Profile: 'Профіль',
  'Close profile': 'Закрити профіль',
  'Profile photos': 'Фото профілю',
  'Change photo': 'Змінити фото',
  Phone: 'Телефон',
  'Show all saved messages': 'Показати всі збережені повідомлення',
  'Shared media': 'Спільні медіа',

  // roster
  Someone: 'Хтось',
  'Nobody yet': 'Ще нікого',

  // senderSearch
  'from:': 'від:',
  'Clear from: {sender}': 'Прибрати відбір за відправником: {sender}',
  'Search by member': 'Пошук за учасником',
  'No members found': 'Учасників не знайдено',
  'Loading members…': 'Завантаження учасників…',

  // articleView
  'This page cannot be shown in the app':
    'Цю сторінку не можна показати в програмі',
  'View picture': 'Переглянути зображення',
  'Show less': 'Згорнути',
  'Show all': 'Показати все',
  'Show on the map': 'Показати на карті',
  'This part does not show in this app': 'Цю частину програма не показує',
  'Post: {post}': 'Допис: {post}',
  'Read the post': 'Читати допис',
  '⚡ Read here': '⚡ Читати тут',
  Article: 'Стаття',
  'Open the site': 'Відкрити сайт',
  'Close article': 'Закрити статтю',

  // cameraView
  'Allow the camera to take a photo.':
    'Дозвольте доступ до камери, щоб зробити фото.',
  'No camera found.': 'Камеру не знайдено.',
  'Another app is using the camera.': 'Камеру використовує інша програма.',
  'Could not open the camera.': 'Не вдалося відкрити камеру.',
  'Could not record a video.': 'Не вдалося записати відео.',
  'Stop recording': 'Зупинити запис',
  'Record a video': 'Записати відео',
  'Take a photo': 'Зробити фото',
  'Switch camera': 'Перемкнути камеру',

  // cardsView
  Story: 'Історія',
  Gift: 'Подарунок',
  Giveaway: 'Розіграш',
  Bill: 'Рахунок',
  'Paid media': 'Платні медіа',
  Game: 'Гра',
  Event: 'Подія',
  'Group invite': 'Запрошення до групи',
  'Open link': 'Відкрити посилання',
  'Go to the message': 'Перейти до повідомлення',
  'View media': 'Переглянути медіа',
  'Checklist: {title}': 'Список справ: {title}',
  '{done} of {count} done': 'Виконано {done} з {count}',
  'This account cannot tick these tasks':
    'Цей обліковий запис не може позначати ці справи',
  'Add a task': 'Додати справу',
  'New task': 'Нова справа',

  // gifs
  'GIF saved': 'GIF збережено',
  'Send GIF {number}': 'Надіслати GIF {number}',
  'Remove GIF {number}': 'Прибрати GIF {number}',
  'Saved GIFs': 'Збережені GIF',
  'GIFs found': 'Знайдені GIF',
  'Loading GIFs…': 'Завантаження GIF…',
  'Could not search GIFs': 'Не вдалося знайти GIF',
  'No GIFs found': 'GIF не знайдено',
  'More GIFs': 'Ще GIF',
  'Could not load GIFs': 'Не вдалося завантажити GIF',
  'No saved GIFs. Save one from the menu of a message with a GIF.':
    'Збережених GIF немає. Збережіть GIF через меню повідомлення.',
  'Search GIFs': 'Пошук GIF',

  // libraryUpdates
  'This is not a music file': 'Це не музичний файл',
  'There is no space left for more songs': 'Немає місця для нових пісень',
  'Could not add to the library: {error}':
    'Не вдалося додати до бібліотеки: {error}',
  'These songs are in your library already':
    'Ці пісні вже є у вашій бібліотеці',
  'This is in your library already': 'Це вже є у вашій бібліотеці',
  'Added to your library: {song}': 'Додано до вашої бібліотеки: {song}',
  'Added {count} songs to your library': {
    one: 'До вашої бібліотеки додано {count} пісню',
    few: 'До вашої бібліотеки додано {count} пісні',
    many: 'До вашої бібліотеки додано {count} пісень',
    other: 'До вашої бібліотеки додано {count} пісні',
  },
  '{added}; {failed} could not be added':
    '{added}; не вдалося додати: {failed}',
  'Music library: {error}': 'Музична бібліотека: {error}',
  'This is not a link': 'Це не посилання',
  'Links to YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal and Bandcamp can be added':
    'Можна додавати посилання на YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal і Bandcamp',
  'Adding to your library…': 'Додавання до бібліотеки…',
  'Plays next: {song}': 'Гратиме наступною: {song}',
  'Could not play: {error}': 'Не вдалося відтворити: {error}',

  // libraryView
  Pause: 'Призупинити',
  Play: 'Відтворити',
  'More for {song}': 'Більше про «{song}»',
  Newest: 'Найновіші',
  Artist: 'Виконавець',
  'Repeat: off': 'Повтор: вимкнено',
  'Repeat: all': 'Повтор: усе',
  'Repeat: one song': 'Повтор: одна пісня',
  Playlists: 'Списки відтворення',
  'All songs': 'Усі пісні',
  'New playlist': 'Новий список відтворення',
  Playlist: 'Список відтворення',
  'Add from device': 'Додати з пристрою',
  'Add a folder': 'Додати папку',
  'Add a link': 'Додати посилання',
  'Play all': 'Відтворити все',
  Shuffle: 'Перемішати',
  'Up next': 'Далі в черзі',
  'Delete playlist': 'Видалити список відтворення',
  'Sort by': 'Сортувати за',
  'Opening your library…': 'Відкриття бібліотеки…',
  'Nothing found': 'Нічого не знайдено',
  'No songs in this playlist yet': 'У цьому списку ще немає пісень',
  'No music yet. Add songs from this device, a link, or a message’s menu.':
    'Музики ще немає. Додайте пісні з цього пристрою, за посиланням або через меню повідомлення.',
  'Send music': 'Надіслати музику',
  'Close music': 'Закрити музику',
  'Adding…': 'Додавання…',
  'Search music': 'Пошук музики',
  'Choose from device': 'Вибрати на пристрої',
  Songs: 'Пісні',
  '{count} songs · {size} on this device': {
    one: '{count} пісня · {size} на цьому пристрої',
    few: '{count} пісні · {size} на цьому пристрої',
    many: '{count} пісень · {size} на цьому пристрої',
    other: '{count} пісні · {size} на цьому пристрої',
  },
  'Close this': 'Закрити це',
  'Song menu': 'Меню пісні',
  'Play next': 'Відтворити наступною',
  'Open in its app': 'Відкрити в її програмі',
  'Open in {app}': 'Відкрити в {app}',
  'Send to chat': 'Надіслати в чат',
  Rename: 'Перейменувати',
  'A link: its music is not kept here':
    'Посилання: сама музика тут не зберігається',
  'Playlists with “{song}”': 'Списки відтворення з «{song}»',
  'Send to': 'Кому надіслати',
  'Send “{song}” to…': 'Кому надіслати «{song}»',
  'Search chats': 'Пошук чатів',
  'Nothing is playing': 'Нічого не відтворюється',
  'Link to a song': 'Посилання на пісню',
  'YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal or Bandcamp. The link is kept, not its music.':
    'YouTube, YouTube Music, Spotify, SoundCloud, Apple Music, Deezer, Tidal або Bandcamp. Зберігається посилання, а не сама музика.',
  'Playlist name': 'Назва списку відтворення',
  'Delete this playlist?': 'Видалити цей список відтворення?',
  'Its songs stay in your library.': 'Його пісні лишаться у вашій бібліотеці.',
  'Title and artist': 'Назва й виконавець',
  'Remove song': 'Прибрати пісню',
  'Remove “{song}”?': 'Прибрати «{song}»?',
  'The link goes from your library.': 'Посилання зникне з вашої бібліотеки.',
  'The song goes from this device. Messages keep theirs.':
    'Пісня зникне з цього пристрою. У повідомленнях вона лишиться.',

  // linkCard
  'Link preview': 'Попередній перегляд посилання',
  'No link preview': 'Без попереднього перегляду посилання',
  Smaller: 'Менше',
  'Below the text': 'Під текстом',
  'Above the text': 'Над текстом',
  'Send without link preview': 'Надіслати без попереднього перегляду посилання',

  // linkMediaView
  'Downloading…': 'Завантаження…',
  'Downloaded media': 'Завантажені медіа',
  'Album of {count}': 'Альбом: {count}',
  'Play from {site}': 'Відтворити з {site}',
  'Play or download from {site}': 'Відтворити або завантажити з {site}',
  'Play / Download': 'Відтворити / Завантажити',

  // mediaEditor
  Free: 'Довільно',
  Original: 'Як в оригіналі',
  Square: 'Квадрат',
  White: 'Білий',
  Black: 'Чорний',
  Red: 'Червоний',
  Orange: 'Помаранчевий',
  Yellow: 'Жовтий',
  Green: 'Зелений',
  Blue: 'Синій',
  Purple: 'Фіолетовий',

  // mediaEditorView
  'This cannot be edited here': 'Це не можна редагувати тут',
  'The edited file could not be made':
    'Не вдалося створити відредагований файл',
  Colour: 'Колір',
  Shape: 'Форма',
  'Text on the photo': 'Текст на фото',
  Crop: 'Обрізати',
  Draw: 'Малювати',
  Turn: 'Повернути',
  Mirror: 'Віддзеркалити',
  Undo: 'Скасувати дію',
  Dismiss: 'Прибрати',
  'Not sent': 'Не надіслано',
  'Nobody can join by this link any more. Go on?':
    'За цим посиланням більше ніхто не зможе приєднатися. Продовжити?',
  'Delete this quick reply?': 'Видалити цю швидку відповідь?',
  'Delete this folder? Its chats stay.':
    'Видалити цю папку? Її чати залишаться.',
  'Chat archived': 'Чат перенесено до архіву',
  '{count} chats archived': {
    one: '{count} чат перенесено до архіву',
    few: '{count} чати перенесено до архіву',
    many: '{count} чатів перенесено до архіву',
    other: '{count} чату перенесено до архіву',
  },
  'Chat taken out of the Archive': 'Чат повернуто з архіву',
  '{count} chats taken out of the Archive': {
    one: '{count} чат повернуто з архіву',
    few: '{count} чати повернуто з архіву',
    many: '{count} чатів повернуто з архіву',
    other: '{count} чату повернуто з архіву',
  },
  'This video cannot be trimmed here.': 'Це відео не можна обрізати тут.',
  'Start##of a video': 'Початок',
  End: 'Кінець',
  'Length {moment}': 'Тривалість {moment}',
  Cover: 'Обкладинка',
  'Edit photo': 'Редагувати фото',
  'Edit video': 'Редагувати відео',
  'Working…': 'Обробка…',
  'The photo as it will be sent': 'Фото, яким його буде надіслано',

  // mediaView
  Preparing: 'Підготовка',
  Loading: 'Завантаження',
  Uploading: 'Вивантаження',
  Downloading: 'Завантаження',
  '🔥 Deleted in Telegram · kept here':
    '🔥 Видалено в Telegram · збережено тут',
  '🔥 View once · kept here': '🔥 Один перегляд · збережено тут',
  '🔥 {seconds}s': '🔥 {seconds} с',
  '🔥 Destroying…': '🔥 Знищення…',
  '🔥 Timer running': '🔥 Таймер працює',
  'Opens it in Telegram, which starts its self-destruct timer':
    'Відкриває це в Telegram, і там запускається таймер самознищення',
  '🔥 Open · {seconds}s timer': '🔥 Відкрити · таймер {seconds} с',
  '🔥 Open · view once': '🔥 Відкрити · один перегляд',
  'Play video': 'Відтворити відео',
  'Open GIF': 'Відкрити GIF',
  'Open photo': 'Відкрити фото',
  Sending: 'Надсилання',
  'Pause video message': 'Призупинити відеоповідомлення',
  'Play video message': 'Відтворити відеоповідомлення',
  'Video message controls': 'Керування відеоповідомленням',
  Seek: 'Перемотати',
  'Sticker {sticker}: open its pack': 'Стікер {sticker}: відкрити його набір',
  Sticker: 'Стікер',
  'Not played yet': 'Ще не прослухано',
  'Pause voice message': 'Призупинити голосове повідомлення',
  'Pause audio': 'Призупинити аудіо',
  'Play voice message': 'Відтворити голосове повідомлення',
  'Play audio': 'Відтворити аудіо',
  'Voice message position': 'Позиція в голосовому повідомленні',
  'Audio position': 'Позиція в аудіо',
  'Download {file}': 'Завантажити {file}',
  'Save {file}': 'Зберегти {file}',
  FILE: 'ФАЙЛ',
  'Preparing…': 'Підготовка…',
  'Download failed · tap to retry':
    'Не вдалося завантажити · торкніться, щоб повторити',
  '{size} · tap to save': '{size} · торкніться, щоб зберегти',
  'Media viewer': 'Перегляд медіа',
  'Close viewer': 'Закрити перегляд',
  '{number} of {count}': '{number} з {count}',
  Previous: 'Попереднє',

  // ownPhotos
  'Current photo': 'Поточне фото',
  'Photo {number}': 'Фото {number}',
  Current: 'Поточне',
  'Set photo {number}': 'Установити фото {number}',
  'Set photo': 'Установити фото',
  'Delete current photo': 'Видалити поточне фото',
  'Delete photo {number}': 'Видалити фото {number}',
  'Your photos': 'Ваші фото',
  'Photos of {panel}': 'Фото: {panel}',
  'Close photos': 'Закрити фото',
  'Add photo': 'Додати фото',
  'No photo': 'Немає фото',

  // ownStories
  'Add a photo or video': 'Додати фото або відео',
  'Photo or video of the story': 'Фото або відео історії',
  'Remove the file': 'Прибрати файл',
  'Add a story': 'Додати історію',
  'What is new?': 'Що нового?',
  'Words of the story': 'Текст історії',
  'Who sees it': 'Хто це бачить',
  'No contacts on this account yet':
    'У цьому обліковому записі ще немає контактів',
  'People who see it': 'Люди, які це бачать',
  'Put up': 'Опублікувати',

  // places
  '15 minutes': '15 хвилин',
  '1 hour': '1 година',
  '8 hours': '8 годин',
  '{minutes} min': '{minutes} хв',
  '{hours} h': '{hours} год',
  '{hours} h {minutes} min': '{hours} год {minutes} хв',
  '{time} left': 'Лишилося {time}',
  'Live location': 'Геопозиція наживо',
  'Sharing ended': 'Трансляцію завершено',
  'Where it started': 'Де її почато',
  'Updated just now': 'Оновлено щойно',
  'Updated {time} ago': 'Оновлено {time} тому',

  // placesView
  'The map could not be loaded. Check the connection.':
    'Не вдалося завантажити карту. Перевірте з’єднання.',
  'Could not stop sharing: {error}': 'Не вдалося припинити трансляцію: {error}',
  'Show on the map: {title}': 'Показати на карті: {title}',
  'Stop sharing': 'Припинити трансляцію',
  'Sharing your live location': 'Транслюється ваша геопозиція',
  'this chat': 'цей чат',
  'a chat': 'чат',
  'Live location in {chat}': 'Геопозиція наживо: {chat}',
  'Stop sharing your live location in {chat}':
    'Припинити трансляцію геопозиції: {chat}',
  'Live locations you share': 'Де ви транслюєте геопозицію',
  'Send location': 'Надіслати місце',
  'My location': 'Моє місце',
  'Finding where you are…': 'Визначаємо, де ви…',
  'Name of the place (optional)': 'Назва місця (необов’язково)',
  'Name of the place': 'Назва місця',
  'Send this location': 'Надіслати це місце',
  'Move the map, or tap the target for where you are':
    'Посуньте карту або торкніться прицілу',
  'Share live location': 'Транслювати геопозицію',
  'Share live location…': 'Транслювати геопозицію…',
  'Updates as you move, until its time ends': 'Оновлюється, доки не мине час',
  'Share for': 'Як довго транслювати',
  'Share for {time}': 'Транслювати: {time}',
  'Open in maps app': 'Відкрити в програмі карт',

  // player
  Player: 'Програвач',
  'Previous track': 'Попередній запис',
  'Next track': 'Наступний запис',
  'Go to {title}': 'Перейти: {title}',
  'Playback speed {rate}×': 'Швидкість відтворення {rate}×',
  'Close player': 'Закрити програвач',
  '{at} of {length}': '{at} з {length}',

  // poll
  'No end': 'Без завершення',
  'Final results': 'Остаточні результати',
  'Anonymous quiz': 'Анонімна вікторина',
  Quiz: 'Вікторина',
  'Anonymous poll': 'Анонімне опитування',
  'Public poll': 'Відкрите опитування',
  'No answers': 'Немає відповідей',
  'No votes': 'Немає голосів',
  '{count} answers': {
    one: '{count} відповідь',
    few: '{count} відповіді',
    many: '{count} відповідей',
    other: '{count} відповіді',
  },
  '{count} votes': {
    one: '{count} голос',
    few: '{count} голоси',
    many: '{count} голосів',
    other: '{count} голосу',
  },
  'Enter a question': 'Введіть запитання',
  'The question is longer than {count} characters':
    'Запитання довше за дозволене: щонайбільше {count} символів',
  'Add at least two options': 'Додайте щонайменше два варіанти',
  'An option is longer than {count} characters':
    'Варіант довший за дозволений: щонайбільше {count} символів',
  'Two options are the same': 'Два варіанти однакові',
  'Choose the correct answer': 'Виберіть правильну відповідь',
  'The explanation is longer than {count} characters':
    'Пояснення довше за дозволене: щонайбільше {count} символів',

  // pollView
  'your vote': 'ваш голос',
  'correct answer': 'правильна відповідь',
  'wrong answer': 'неправильна відповідь',
  '+ Add an option': '+ Додати варіант',
  'Your option, then Enter': 'Ваш варіант, а тоді Enter',
  'New option': 'Новий варіант',
  'Poll: {question}': 'Опитування: {question}',
  Options: 'Варіанти',
  Results: 'Результати',
  'Added by {name}': 'Додано: {name}',
  'Who voted for {option}': 'Хто голосував за «{option}»',
  Explanation: 'Пояснення',
  Vote: 'Проголосувати',
  'You can vote once it is sent':
    'Голосувати можна буде, коли його буде надіслано',
  '{voters} · Results after the poll closes':
    '{voters} · Результати з’являться після закриття опитування',
  'Anonymous voting': 'Анонімне голосування',
  'Multiple answers': 'Кілька відповідей',
  'Quiz mode': 'Режим вікторини',
  'Others may add options': 'Інші можуть додавати варіанти',
  'Remove: {what}': 'Прибрати: {what}',
  'New quiz': 'Нова вікторина',
  'New poll': 'Нове опитування',
  'Ask a question': 'Поставте запитання',
  Question: 'Запитання',
  'More about it (optional)': 'Докладніше (необов’язково)',
  'About the poll': 'Про опитування',
  'Picture for the poll': 'Зображення для опитування',
  'Correct answer: option {number}': 'Правильна відповідь: варіант {number}',
  'Add an option': 'Додати варіант',
  'Option {number}': 'Варіант {number}',
  'Picture for option {number}': 'Зображення для варіанта {number}',
  'Remove option {number}': 'Прибрати варіант {number}',
  'You have added the most options.':
    'Ви додали найбільшу кількість варіантів.',
  'You can add {count} more options.': {
    one: 'Можна додати ще {count} варіант.',
    few: 'Можна додати ще {count} варіанти.',
    many: 'Можна додати ще {count} варіантів.',
    other: 'Можна додати ще {count} варіанта.',
  },
  'Ends after': 'Завершиться через',
  'Tap the circle by the correct answer.':
    'Торкніться кружечка біля правильної відповіді.',
  'Explanation (optional)': 'Пояснення (необов’язково)',
  'If you stop this poll now, nobody will be able to vote in it anymore. This cannot be undone.':
    'Якщо зупинити опитування зараз, у ньому більше ніхто не зможе проголосувати. Скасувати це не можна.',

  // speechView
  'Hide text': 'Сховати текст',
  'Show as text': 'Показати як текст',
  'To read voice messages on this device, download the languages you need.':
    'Щоб розпізнавати голосові повідомлення на цьому пристрої, завантажте потрібні мови.',
  'Choose languages': 'Вибрати мови',
  'This is in {name}, which is not downloaded yet.':
    'Мова повідомлення — {name}; її ще не завантажено.',
  'Download {name} ({size})': 'Завантажити: {name} ({size})',
  'Transcribe again as': 'Розпізнати знову як',
  'Transcribe again as…': 'Розпізнати знову як…',
  'Stop reading': 'Зупинити розпізнавання',
  'Voice message as text': 'Голосове повідомлення текстом',
  'Reading…': 'Розпізнавання…',
  'Waiting for the one before…': 'Чекає на попереднє…',
  'No words recognized.': 'Слів не розпізнано.',
  'Downloading… {done} of {size}': 'Завантаження… {done} з {size}',
  'A newer model is there, {size}': 'Є новіша модель, {size}',
  'On this device': 'На цьому пристрої',
  '{size}, with {others}': '{size}, разом із: {others}',
  'Only {name}': 'Лише {name}',
  Update: 'Оновити',
  Download: 'Завантажити',
  '{name} is written': '{name}: письмо',
  'Delete {size}': 'Видалити {size}',
  'Delete all languages': 'Видалити всі мови',
  'Forget the text kept': 'Забути збережений текст',
  'Forget the {count} texts kept': {
    one: 'Забути {count} збережений текст',
    few: 'Забути {count} збережені тексти',
    many: 'Забути {count} збережених текстів',
    other: 'Забути {count} збереженого тексту',
  },
  'Voice messages are read as text in the apps, not in a browser.':
    'Голосові повідомлення розпізнаються як текст у програмах, а не в браузері.',
  'Voice messages are read by': 'Хто розпізнає голосові повідомлення',
  'Who reads them': 'Хто їх розпізнає',
  'This device': 'Цей пристрій',
  'The recordings stay here. Works offline.':
    'Записи лишаються тут. Працює без мережі.',
  'This build has no recognizer of its own.':
    'Ця збірка не має власного розпізнавача.',
  "{networks}'s servers": 'Сервери {networks}',
  'In {networks} chats only; other chats are read on this device.':
    'Лише в чатах {networks}; в інших чатах розпізнає цей пристрій.',
  'This build cannot read voice messages on the device.':
    'Ця збірка не може розпізнавати голосові повідомлення на пристрої.',
  Languages: 'Мови',
  'Downloaded from Telegram on Hugging Face when you press Download, and used on this device only.':
    'Завантажуються від Telegram на Hugging Face, коли ви натискаєте «Завантажити», і використовуються лише на цьому пристрої.',
  'Auto-Detect': 'Автовизначення',
  'Hears which language it is. Off: only the languages ticked below.':
    'Визначає мову на слух. Якщо вимкнено — лише мови, позначені нижче.',
  'Search languages': 'Пошук мов',

  // stars
  'Starred messages': 'Повідомлення із зіркою',
  'No message has a star yet.': 'Ще немає повідомлень із зіркою.',

  // stickerShelf
  'Sticker saved': 'Стікер збережено',
  'Remove sticker {sticker}': 'Прибрати стікер {sticker}',
  'Sticker {sticker}': 'Стікер {sticker}',
  'No stickers found': 'Стікерів не знайдено',
  'Saved and recent': 'Збережені й нещодавні',
  'No stickers yet. Save one from a chat, or tap a sticker to add its pack.':
    'Стікерів ще немає. Збережіть стікер із чату або торкніться його, щоб додати набір.',
  'No recent stickers': 'Нещодавніх стікерів немає',
  'No saved stickers. A sticker’s menu in a chat has “Save sticker”.':
    'Збережених стікерів немає. У меню стікера в чаті є «Зберегти стікер».',
  'Remove…': 'Прибрати…',
  'Search by emoji or name': 'Пошук за емодзі або назвою',
  'Search stickers': 'Пошук стікерів',
  'Sticker packs': 'Набори стікерів',
  'Recent stickers': 'Нещодавні стікери',
  'Saved stickers': 'Збережені стікери',
  'Could not load stickers': 'Не вдалося завантажити стікери',

  // stories
  'Reply sent': 'Відповідь надіслано',
  'The reaction was not sent': 'Реакцію не надіслано',
  'The reaction was not sent: {error}': 'Реакцію не надіслано: {error}',

  // storiesView
  'Your stories': 'Ваші історії',
  'Stories of {person}': 'Історії: {person}',
  'Nobody saw it yet': 'Ще ніхто не бачив',
  'Seen by {count}: {names}': 'Переглянули ({count}): {names}',
  'Delete story': 'Видалити історію',
  'Previous person': 'Попередня людина',
  'Next person': 'Наступна людина',
  'Close stories': 'Закрити історії',
  'Could not load the stories': 'Не вдалося завантажити історії',
  'Previous story': 'Попередня історія',
  'Next story': 'Наступна історія',
  'Reply…': 'Відповідь…',
  'Reply to story': 'Відповісти на історію',
  'Send reply': 'Надіслати відповідь',
  'Could not load the posts': 'Не вдалося завантажити дописи',

  // viewerVideo
  "This video doesn't play here.": 'Це відео тут не відтворюється.',
  'Save video': 'Зберегти відео',
  'Video player': 'Відеопрогравач',
  'Video controls': 'Керування відео',
  Volume: 'Гучність',
  'Picture in picture': 'Картинка в картинці',
  'Leave full screen': 'Вийти з повноекранного режиму',
  'Full screen': 'На весь екран',
  'Unmute##sound': 'Увімкнути звук',
  'Mute##sound': 'Вимкнути звук',
  'Playback speed {rate}': 'Швидкість відтворення {rate}',

  // libraryView
  'Title##of a song': 'Назва',

  // mediaView
  'Next##picture': 'Наступне',

  // activity
  typing: 'друкує',
  'recording a video': 'записує відео',
  'sending a video': 'надсилає відео',
  'recording a voice message': 'записує голосове повідомлення',
  'sending a voice message': 'надсилає голосове повідомлення',
  'sending a photo': 'надсилає фото',
  'sending a file': 'надсилає файл',
  'choosing a sticker': 'вибирає стікер',
  'choosing a location': 'вибирає місце',
  'choosing a contact': 'вибирає контакт',
  'playing a game': 'грає в гру',
  'recording a video message': 'записує відеоповідомлення',
  'sending a video message': 'надсилає відеоповідомлення',
  '{name} is {doing}…': '{name} {doing}…',
  '{name} and {other} are typing…': '{name} і {other} друкують…',
  '{name} and {count} others are typing…': '{name} і ще {count} друкують…',

  // bots
  'This button opens nothing this app can open':
    'Ця кнопка не відкриває нічого, що може відкрити програма',
  'Paying is not possible in this app': 'У цій програмі не можна платити',
  'the bot': 'бот',
  Buttons: 'Кнопки',
  'What {command} takes': 'Що приймає {command}',
  '{name} (needed)': '{name} (обов’язково)',
  Commands: 'Команди',
  'Bot keyboard': 'Клавіатура бота',
  'Bot keyboard keys': 'Клавіші клавіатури бота',
  'What can this bot do?': 'Що вміє цей бот?',
  'Close question': 'Закрити запитання',
  'Open this bot’s app?': 'Відкрити програму цього бота?',
  'Open this page?': 'Відкрити цю сторінку?',
  'It is a web page and opens in your browser, outside this app. It may not work there: it is made for Telegram’s own apps.':
    'Це вебсторінка, вона відкриється у вашому браузері, поза цією програмою. Там вона може не працювати: її зроблено для програм самого Telegram.',
  'It opens in your browser, outside this app.':
    'Вона відкриється у вашому браузері, поза цією програмою.',
  'Send your phone number?': 'Надіслати ваш номер телефону?',
  '{title} will see your phone number.': '{title} побачить ваш номер телефону.',
  'The bot says': 'Бот каже',

  // carriage
  'Sent as text message (SMS/MMS)':
    'Надіслано як текстове повідомлення (SMS/MMS)',
  'Sent by RCS': 'Надіслано через RCS',
  'Text message (SMS/MMS)': 'Текстове повідомлення (SMS/MMS)',
  Message: 'Повідомлення',
  'Text message': 'Текстове повідомлення',
  'RCS message': 'Повідомлення RCS',
  'Allow SMS and MMS': 'Дозволити SMS і MMS',
  'Your carrier may charge for each one. Turned off, no new one is sent from here; one that already waits for your phone still goes.':
    'Оператор може брати плату за кожне. Якщо вимкнути, нові звідси не надсилатимуться; те, що вже чекає на ваш телефон, усе одно піде.',
  'Off, and RCS is off on your phone or not connected yet: this app sends nothing for now. Turn RCS on in Google Messages on the phone. Your carrier may charge for SMS and MMS.':
    'Вимкнено, а RCS на вашому телефоні вимкнено або ще не під’єднано: зараз програма нічого не надсилає. Увімкніть RCS у Google Messages на телефоні. Оператор може брати плату за SMS і MMS.',
  'Off: this app sends by RCS only. Your carrier may charge for SMS and MMS. If your phone is set to resend failed RCS messages as text, turn that off there too.':
    'Вимкнено: програма надсилає лише через RCS. Оператор може брати плату за SMS і MMS. Якщо телефон налаштовано повторно надсилати невдалі повідомлення RCS як текстові, вимкніть це й там.',
  'This sender takes no answers': 'Цей відправник не приймає відповідей',
  'RCS is off on your phone or not connected yet, so this chat would go by SMS or MMS. Your carrier may charge for each message. Turn RCS on in Google Messages on the phone, or allow SMS and MMS here.':
    'RCS на вашому телефоні вимкнено або ще не під’єднано, тож цей чат ішов би через SMS або MMS. Оператор може брати плату за кожне повідомлення. Увімкніть RCS у Google Messages на телефоні або дозвольте SMS і MMS тут.',
  'This chat goes by SMS or MMS, which is off. Your carrier may charge for each message.':
    'Цей чат іде через SMS або MMS, а їх вимкнено. Оператор може брати плату за кожне повідомлення.',

  // chatFace
  'Connecting to proxy…': 'З’єднання з проксі…',
  'Connecting…': 'З’єднання…',
  'Updating…': 'Оновлення…',
  Paused: 'Призупинено',
  'Logged out. Log in again under Accounts in the menu.':
    'Ви вийшли. Увійдіть знову в розділі «Облікові записи» в меню.',
  'This login is in use somewhere else. Restart the app to connect here.':
    'Цей вхід використовується деінде. Перезапустіть програму, щоб під’єднатися тут.',
  'This account is temporarily banned. Restart the app when the ban ends.':
    'Цей обліковий запис тимчасово заблоковано. Перезапустіть програму, коли блокування закінчиться.',
  'This version of the app is too old to connect. Update the app.':
    'Ця версія програми застаріла й не може під’єднатися. Оновіть програму.',
  'The connection was refused. Restart the app to try again.':
    'У з’єднанні відмовлено. Перезапустіть програму, щоб спробувати ще раз.',
  online: 'онлайн',
  'last seen just now': 'остання активність щойно',
  'last seen {count} minutes ago': {
    one: 'остання активність {count} хвилину тому',
    few: 'остання активність {count} хвилини тому',
    many: 'остання активність {count} хвилин тому',
    other: 'остання активність {count} хвилини тому',
  },
  Today: 'Сьогодні',
  'last seen at {time}': 'остання активність о {time}',
  Yesterday: 'Учора',
  'last seen yesterday at {time}': 'остання активність учора о {time}',
  'last seen {day} at {time}': 'остання активність: {day} о {time}',
  'last seen recently': 'остання активність нещодавно',
  'last seen within a week': 'остання активність протягом тижня',
  'last seen within a month': 'остання активність протягом місяця',
  'last seen a long time ago': 'остання активність давно',
  'not shown: your online status is off':
    'не показано: ваш статус «онлайн» вимкнено',
  'online status could not be read': 'не вдалося прочитати статус «онлайн»',

  // commands
  'The original message is not available': 'Початкове повідомлення недоступне',
  'Could not delete the chat: {error}': 'Не вдалося видалити чат: {error}',
  'Could not change auto-delete: {error}':
    'Не вдалося змінити автовидалення: {error}',
  'Could not log out: {error}': 'Не вдалося вийти: {error}',
  'Could not turn notifications on: {error}':
    'Не вдалося ввімкнути сповіщення: {error}',

  // finder
  'There are no messages here': 'Тут немає повідомлень',
  All: 'Усі',
  'Photos and videos': 'Фото й відео',
  Links: 'Посилання',
  Voice: 'Голосові',
  'This chat': 'Цей чат',
  'Public posts': 'Публічні дописи',
  'Find messages': 'Знайти повідомлення',
  'Words or #hashtag': 'Слова або #хештег',
  Where: 'Де',
  'From##date': 'Від',
  'From date': 'Від дати',
  'To##date': 'До',
  'To date': 'До дати',
  'That is all': 'Це все',

  // push
  'The notification worker did not start.': 'Службу сповіщень не запущено.',
  'This browser cannot show notifications.':
    'Цей браузер не може показувати сповіщення.',
  'Notifications are blocked for this site. Allow them in the browser’s site settings.':
    'Сповіщення для цього сайту заблоковано. Дозвольте їх у налаштуваннях сайту в браузері.',

  // reactions
  'Could not read the list': 'Не вдалося прочитати список',
  'All {total}': 'Усі {total}',
  'All reactions': 'Усі реакції',
  '{emoji} reactions': 'Реакції {emoji}',
  'Who reacted': 'Хто відреагував',
  'Double tap reaction': 'Реакція на подвійне натискання',
  'A double tap on a message adds it. Kept with {account}.':
    'Подвійне натискання на повідомлення додає її. Зберігається в обліковому записі {account}.',
  'A double tap on a message adds it. Kept on this device.':
    'Подвійне натискання на повідомлення додає її. Зберігається на цьому пристрої.',

  // settingsView
  'Privacy and lock': 'Приватність і блокування',
  Appearance: 'Вигляд',
  'Data and downloads': 'Дані й завантаження',
  Shortcuts: 'Клавіші',
  Transcription: 'Мовлення',
  'Storage of {account}': 'Сховище: {account}',
  'Search settings': 'Пошук налаштувань',
  'Settings found': 'Знайдені налаштування',
  'No setting has this name.': 'Налаштування з такою назвою немає.',

  // shortcuts
  'Search all chats': 'Шукати в усіх чатах',
  'Search in the chat': 'Шукати в чаті',
  'Next chat': 'Наступний чат',
  'Previous chat': 'Попередній чат',
  'Next chat with unread messages':
    'Наступний чат із непрочитаними повідомленнями',
  'Previous chat with unread messages':
    'Попередній чат із непрочитаними повідомленнями',
  'Close the chat': 'Закрити чат',
  'Archived chats': 'Архівовані чати',
  'Folder 2': 'Папка 2',
  'Folder 3': 'Папка 3',
  'Folder 4': 'Папка 4',
  'Folder 5': 'Папка 5',
  'Folder 6': 'Папка 6',
  'Folder 7': 'Папка 7',
  'Folder 8': 'Папка 8',
  'Next folder': 'Наступна папка',
  'Previous folder': 'Попередня папка',
  'Mark the chat as read': 'Позначити чат прочитаним',
  'Mute or unmute the chat': 'Вимкнути або ввімкнути звук чату',
  'Pin or unpin the chat': 'Закріпити або відкріпити чат',
  'Archive or unarchive the chat': 'Архівувати чат або повернути з архіву',
  'Delete the chat (asks first)': 'Видалити чат (спершу запитає)',
  'Chat info': 'Про чат',
  'Chat menu': 'Меню чату',
  'Edit your last message (in an empty message field)':
    'Редагувати своє останнє повідомлення (у порожньому полі)',
  'Reply to the message above': 'Відповісти на повідомлення вище',
  'Reply to the message below': 'Відповісти на повідомлення нижче',
  'Attach a file': 'Прикріпити файл',
  'Record a voice message': 'Записати голосове повідомлення',
  'Play or pause': 'Відтворити або призупинити',
  'Close the player': 'Закрити програвач',
  'Previous photo, video or story': 'Попереднє фото, відео або історія',
  'Next photo, video or story': 'Наступне фото, відео або історія',
  'Close what is open on top': 'Закрити те, що відкрито зверху',
  'Keyboard shortcuts': 'Комбінації клавіш',
  'Day or night mode': 'Денний або нічний режим',
  'Minimise the window': 'Згорнути вікно',
  'Close the window': 'Закрити вікно',
  Quit: 'Завершити роботу',
  Chats: 'Чати',
  Folders: 'Папки',
  'The open chat': 'Відкритий чат',
  Messages: 'Повідомлення',
  'Chosen text in the message field': 'Вибраний текст у полі повідомлення',
  Viewer: 'Перегляд медіа',
  App: 'Програма',
  'That key writes text: hold Ctrl or Alt with it':
    'Ця клавіша вводить текст: утримуйте з нею Ctrl або Alt',

  // shortcutsView
  'Stop waiting for keys: {title}': 'Не чекати на клавіші: {title}',
  'Press keys…': 'Натисніть клавіші…',
  'Use the shortcut: {title}': 'Використовувати комбінацію: {title}',
  'Change {keys}: {title}': 'Змінити {keys}: {title}',
  'Add keys: {title}': 'Додати клавіші: {title}',
  'Set keys': 'Задати клавіші',
  'Clear: {title}': 'Прибрати клавіші: {title}',
  'Put back the usual keys: {title}': 'Повернути звичайні клавіші: {title}',
  Reset: 'Скинути',
  '{keys} is also for “{title}”': '{keys} — також для «{title}»',
  'Click keys and press new ones. While the page waits, Esc leaves them as they are.':
    'Клацніть клавіші й натисніть нові. Поки сторінка чекає, Esc лишає їх як є.',
  'Put back all the usual keys': 'Повернути всі звичайні клавіші',

  // sims
  'SMS and MMS only': 'Лише SMS і MMS',
  'Your phone does not say whether it has RCS':
    'Ваш телефон не каже, чи є в нього RCS',
  'SIM card: {sim}': 'SIM-карта: {sim}',
  'From {sim}': 'З {sim}',
  'Change SIM': 'Змінити SIM',
  'This chat stays with this SIM card': 'Цей чат лишається з цією SIM-картою',
  'SIM card': 'SIM-карта',

  // unseen
  'Go to the next mention': 'Перейти до наступної згадки',
  'Right click: all mentions seen': 'Права кнопка: усі згадки переглянуто',
  'Go to the next reaction to you':
    'Перейти до наступної реакції на ваше повідомлення',
  'Right click: all reactions seen': 'Права кнопка: усі реакції переглянуто',

  // chatFace
  'personal chat': 'особистий чат',
  group: 'група',
  channel: 'канал',

  // shellView
  Personal: 'Особисті',
  Groups: 'Групи',
  Channels: 'Канали',
  Folder: 'Папка',
  Read: 'Прочитано',
  Delivered: 'Доставлено',
  'Recording voice message': 'Запис голосового повідомлення',
  'Recording video message': 'Запис відеоповідомлення',
  'Release to cancel': 'Відпустіть, щоб скасувати',
  '‹ Slide to cancel': '‹ Проведіть, щоб скасувати',
  'Record voice message': 'Записати голосове повідомлення',
  'Record video message': 'Записати відеоповідомлення',
  'Send voice message': 'Надіслати голосове повідомлення',
  'Send video message': 'Надіслати відеоповідомлення',
  'Draft: ': 'Чернетка: ',
  Mentioned: 'Вас згадано',
  'Marked unread': 'Позначено непрочитаним',
  'New##unread': 'Нове',
  'Read on this device only. In ghost mode {network} is not told, so your other devices still show it as unread.':
    'Прочитано лише на цьому пристрої. У режимі привида {network} про це не дізнається, тож на інших ваших пристроях чат лишиться непрочитаним.',
  Pinned: 'Закріплено',
  'Press Enter to search {names}.': 'Натисніть Enter, щоб шукати в {names}.',
  'Could not search {names}.': 'Не вдалося виконати пошук у {names}.',
  'On {names}, only the messages on this device are searched.':
    'У {names} пошук охоплює лише повідомлення на цьому пристрої.',
  'To search a server on {names}, open it.':
    'Щоб шукати на сервері {names}, відкрийте його.',
  'Messages on {names} cannot be searched here yet.':
    'У {names} шукати повідомлення тут ще не можна.',
  'Search results': 'Результати пошуку',
  'Global search': 'Глобальний пошук',
  chat: 'чат',
  'Public chat': 'Публічний чат',
  'Message in {chat}: {text}': 'Повідомлення в чаті «{chat}»: {text}',
  'You: ': 'Ви: ',
  'All messages, by kind and day': 'Усі повідомлення за видом і днем',
  'All messages in {account}, by kind and day':
    'Усі повідомлення в {account} за видом і днем',
  Menu: 'Меню',
  'Reminders and snoozed': 'Нагадування й відкладене',
  'New channel': 'Новий канал',
  'Choose chats': 'Вибрати чати',
  'Mark all as read': 'Позначити все прочитаним',
  Accounts: 'Облікові записи',
  'Day mode': 'Денний режим',
  'Refresh chats': 'Оновити чати',
  Build: 'Збірка',
  'Chat folders': 'Папки чатів',
  '{folder}: {count} unread': '{folder}: непрочитаних {count}',
  'Open chat': 'Відкрити чат',
  'Select a chat to start messaging': 'Виберіть чат, щоб почати листування',
  muted: 'без звуку',
  '{way}, end-to-end encrypted now': '{way}, тепер із наскрізним шифруванням',
  'Auto-delete': 'Автовидалення',
  'Auto-delete menu': 'Меню автовидалення',
  'Go to first message': 'Перейти до першого повідомлення',
  'Create poll': 'Створити опитування',
  'Loading older messages…': 'Завантаження давніших повідомлень…',
  'Loading chats': 'Завантаження чатів',

  // rooms
  'People who are not contacts': 'Люди, яких немає в контактах',
  Bots: 'Боти',
  'Leave out muted chats': 'Без чатів із вимкненим звуком',
  'Leave out read chats': 'Без прочитаних чатів',
  'Leave out archived chats': 'Без архівованих чатів',
  '{online} online': '{online} онлайн',
  'For good': 'Назавжди',
  '1 day': '1 день',
  '1 week': '1 тиждень',
  '30 days': '30 днів',
  'Change the name, photo and description': 'Змінювати назву, фото й опис',
  'Post messages': 'Публікувати повідомлення',
  'Edit the posts of others': 'Редагувати чужі дописи',
  'Add people': 'Додавати людей',
  'Restrict and ban people': 'Обмежувати й блокувати людей',
  'Pin messages': 'Закріплювати повідомлення',
  'Manage topics': 'Керувати темами',
  'Add admins': 'Додавати адміністраторів',
  'Manage calls': 'Керувати дзвінками',
  'Post stories': 'Публікувати історії',
  'Change the tags of others': 'Змінювати чужі позначки',
  'Remain anonymous': 'Залишатися анонімним',
  'Send text messages': 'Надсилати текстові повідомлення',
  'Send photos': 'Надсилати фото',
  'Send videos': 'Надсилати відео',
  'Send files': 'Надсилати файли',
  'Send voice messages': 'Надсилати голосові повідомлення',
  'Send video messages': 'Надсилати відеоповідомлення',
  'Send stickers and GIFs': 'Надсилати стікери й GIF',
  'Send polls': 'Надсилати опитування',
  'Show link previews': 'Показувати попередній перегляд посилань',
  'Create topics': 'Створювати теми',
  'Send messages': 'Надсилати повідомлення',
  'Off##slow mode': 'Вимкнено',
  '10 seconds': '10 секунд',
  '30 seconds': '30 секунд',
  '1 minute': '1 хвилина',
  '5 minutes': '5 хвилин',
  Member: 'Учасник',
  'Add people##button': 'Додати людей',
  'What members may do': 'Що дозволено учасникам',
  'Invite links': 'Посилання-запрошення',
  'Requests to join': 'Запити на вступ',
  'Recent actions': 'Останні дії',
  'Clear history': 'Очистити історію',
  'Groups in common': 'Спільні групи',
  'Similar channels': 'Схожі канали',
  'Quick reply': 'Швидка відповідь',

  // roomsView
  owner: 'власник',
  admin: 'адміністратор',
  restricted: 'обмежено',
  banned: 'заблоковано',
  'All##people': 'Усі',
  Admins: 'Адміністратори',
  'Restricted##people': 'Обмежені',
  'Banned##people': 'Заблоковані',
  '{user} (you)': '{user} (ви)',
  'Change {user}': 'Змінити: {user}',
  Change: 'Змінити',
  'Which members': 'Які учасники',
  'Nobody here': 'Тут нікого немає',
  Subscriber: 'Підписник',
  Admin: 'Адміністратор',
  Restricted: 'З обмеженнями',
  Banned: 'Заблоковано',
  'What they are here': 'Роль тут',
  'What this admin may do': 'Що дозволено цьому адміністраторові',
  'What they may still do': 'Що залишається дозволеним',
  'For how long': 'На який час',
  'Tag beside the name': 'Позначка біля імені',
  'Remove from channel': 'Видалити з каналу',
  'Remove from group': 'Видалити з групи',
  'People to add': 'Кого додати',
  'Send an invite': 'Надіслати запрошення',
  Description: 'Опис',
  'Public address (empty: private)':
    'Публічна адреса (порожньо: приватний чат)',
  'Slow mode: between two messages of one':
    'Повільний режим: час між двома повідомленнями однієї людини',
  'the lasting link': 'постійне посилання',
  ended: 'більше не діє',
  'ends {day}': 'діє до: {day}',
  '{used} of {limit} came': 'прийшло {used} з {limit}',
  '{used} came': 'прийшло: {used}',
  'an admin lets each in': 'кожного впускає адміністратор',
  'everyone with it comes in': 'вступити може кожен, хто його має',
  'New link': 'Нове посилання',
  'End##link': 'Скасувати посилання',
  'Make another': 'Створити інше',
  'Name (only admins see it)': 'Назва (її бачать лише адміністратори)',
  'As it is: {day}': 'Як зараз: {day}',
  'Coming in': 'Вступ',
  'An admin lets each one in': 'Кожного впускає адміністратор',
  'How many may come (0: any number)':
    'Скільки людей може вступити (0: без обмежень)',
  'Make link': 'Створити посилання',
  'Nobody asks to join': 'Запитів на вступ немає',
  'Let in': 'Впустити',
  'Turn down': 'Відхилити',
  'Nothing lately': 'Останнім часом нічого не було',
  'What to clear': 'Що очистити',
  'Some days': 'Окремі дні',
  'Up to and with': 'До (включно)',
  'For whom': 'Для кого',
  'For everyone in it': 'Для всіх у чаті',
  'It goes for everyone, and cannot be brought back. The chat stays.':
    'Історія зникне для всіх, і повернути її не можна. Сам чат залишиться.',
  'It cannot be brought back. The chat stays in the list.':
    'Повернути історію не можна. Чат залишиться у списку.',
  'No folders yet': 'Папок ще немає',
  'Change {folder}': 'Змінити: {folder}',
  Up: 'Вище',
  Down: 'Нижче',
  'New folder': 'Нова папка',
  'No quick replies yet. Keep words you send often, and put them into a message with “/”.':
    'Швидких відповідей ще немає. Збережіть слова, які часто надсилаєте, і вставляйте їх у повідомлення через «/».',
  'Type “/” and the shortcut in an empty message.':
    'Введіть «/» і скорочення в порожньому повідомленні.',
  'Change /{shortcut}': 'Змінити /{shortcut}',
  'New quick reply': 'Нова швидка відповідь',
  'Shortcut, one word': 'Скорочення, одне слово',
  'Text##of a quick reply': 'Текст',
  'Delete quick reply': 'Видалити швидку відповідь',
  'Folder name': 'Назва папки',
  'Kinds of chat': 'Види чатів',
  'Always in it': 'Завжди в папці',
  'Chats in it': 'Чати в папці',
  'Chats in the folder': 'Чати в цій папці',
  'Delete folder': 'Видалити папку',
  'Share folder': 'Поділитися папкою',
  'Channel name': 'Назва каналу',
  'Topic name': 'Назва теми',
  Icon: 'Значок',
  'No icon': 'Без значка',
  Reopen: 'Відкрити знову',
  'Close topic': 'Закрити тему',
  Subscribers: 'Підписники',
  'Manage members': 'Керувати учасниками',
  'Edit channel': 'Редагувати канал',
  'Edit group': 'Редагувати групу',
  'About the business': 'Про компанію',
  'Opening hours': 'Години роботи',
  Email: 'Ел. пошта',
  Website: 'Сайт',
  Catalogue: 'Каталог',
  Verified: 'Підтверджено',
  Premium: 'Premium',
  Scam: 'Шахрай',
  Fake: 'Підробка',
  'Chosen chats': 'Вибрані чати',
  'Stop choosing chats': 'Припинити вибір чатів',
  '{count} chosen': 'Вибрано: {count}',

  // main
  'Enter your e-mail address': 'Введіть свою електронну адресу',
  'Enter your password': 'Введіть свій пароль',
  '{network} does not take such a file from here':
    '{network} не приймає звідси таких файлів',
  'Could not send a message: {error}.':
    'Не вдалося надіслати повідомлення: {error}.',
  'Enter your phone number': 'Введіть свій номер телефону',
  'That message could not be found in this chat.':
    'Цього повідомлення в чаті не знайдено.',
  'This message cannot be edited': 'Це повідомлення не можна редагувати',
  'Video messages cannot be recorded here':
    'Тут не можна записувати відеоповідомлення',
  'Could not download the file.': 'Не вдалося завантажити файл.',
  'This picture cannot be shown here. Tap to save it':
    'Цей знімок не можна показати тут. Торкніться, щоб зберегти його',
  'Tap to load again': 'Торкніться, щоб завантажити знову',
  'Ghost mode is on: turn it off here to open this in Telegram':
    'Увімкнено режим привида: вимкніть його тут, щоб відкрити це в Telegram',
  'Could not open the saved {networks} accounts. Restart the app to try again.':
    'Не вдалося відкрити збережені облікові записи: {networks}. Перезапустіть програму, щоб спробувати ще раз.',
  'Could not load chats. Try refreshing again.':
    'Не вдалося завантажити чати. Спробуйте оновити ще раз.',
  'This message cannot be opened from here':
    'Звідси це повідомлення не можна відкрити',
  'Copied to clipboard': 'Скопійовано',
  'Saved to {where}': 'Збережено: {where}',
  'Stickers added': 'Стікери додано',
  'Stickers removed': 'Стікери прибрано',
  'Could not load the messages: {error}':
    'Не вдалося завантажити повідомлення: {error}',
  'Switch to day theme': 'Увімкнути денну тему',
  'Switch to night theme': 'Увімкнути нічну тему',

  // telegram
  'Telegram does not take this e-mail address. Enter another one.':
    'Telegram не приймає цієї електронної адреси. Введіть іншу.',
  'The e-mail address is incorrect. Try again.':
    'Електронна адреса неправильна. Спробуйте ще раз.',
  'The code expired. Cancel and start again.':
    'Термін дії коду минув. Скасуйте й почніть знову.',
  'The code is incorrect. Try again.': 'Код неправильний. Спробуйте ще раз.',
  'The password is incorrect. Try again.':
    'Пароль неправильний. Спробуйте ще раз.',
  'Telegram requires a wait before trying again.':
    'Telegram просить зачекати перед новою спробою.',
  'Check your Telegram API ID and hash.':
    'Перевірте свої Telegram API ID і hash.',
  'Enter your phone number with its country code.':
    'Введіть номер телефону з кодом країни.',
  'Telegram could not complete the request. Retry or cancel and start again.':
    'Telegram не зміг виконати запит. Повторіть або скасуйте й почніть знову.',

  // topics
  Comments: 'Коментарі',
  Forum: 'Форум',
  closed: 'закрито',
  topic: 'тема',
  'Leave a comment': 'Залишити коментар',
  '{count} comments': {
    one: '{count} коментар',
    few: '{count} коментарі',
    many: '{count} коментарів',
    other: '{count} коментаря',
  },
  'Could not open the comments: {error}':
    'Не вдалося відкрити коментарі: {error}',

  // topicsView
  Draft: 'Чернетка',
  'Topic {topic}': 'Тема: {topic}',
  'Closed##topic': 'Закрито',
  '{count} unread': 'Непрочитаних: {count}',
  'Unread##messages': 'Є непрочитані',
  'Change topic {topic}': 'Змінити тему: {topic}',
  'Mark topic {topic} as read': 'Позначити тему прочитаною: {topic}',
  'Could not load topics': 'Не вдалося завантажити теми',
  'No topics yet': 'Тем ще немає',
  'Loading topics…': 'Завантаження тем…',
  Topics: 'Теми',
  topics: 'теми',
  '{count} topics': {
    one: '{count} тема',
    few: '{count} теми',
    many: '{count} тем',
    other: '{count} теми',
  },
  'New topic': 'Нова тема',

  // bots
  'The bot answered something unexpected.': 'Бот відповів неочікувано.',
  'The network does not say your phone number.':
    'Мережа не повідомляє вашого номера телефону.',

  // joinLink
  'The network could not complete the request.':
    'Мережа не змогла виконати запит.',

  // libraryStore
  'The song is no longer in the library': 'Пісні вже немає в бібліотеці',

  // linkMediaView
  'Downloading… {percent}%': 'Завантаження… {percent}%',

  // mediaEditorView
  'This photo cannot be edited here': 'Це фото не можна редагувати тут',
  'This video cannot be edited here': 'Це відео не можна редагувати тут',

  // mediaOpening

  // ownPhotos
  'The network does not say who this account is.':
    'Мережа не повідомляє, чий це обліковий запис.',

  // ownStories
  'The network answered something the page cannot read.':
    'Мережа відповіла так, що програма не може це прочитати.',

  // people
  'Someone picked is no person to add.':
    'Серед вибраних є хтось, кого не можна додати.',

  // pictureEdit
  'The photo cannot be edited here': 'Фото не можна редагувати тут',
  'The edited photo could not be made':
    'Не вдалося створити відредаговане фото',

  // placesCalls
  'This device does not say where it is. Pick a point on the map.':
    'Цей пристрій не повідомляє, де він. Виберіть точку на карті.',

  // songLinks
  'The song could not be read': 'Не вдалося прочитати пісню',

  // speechView
  'Reading… {percent}%': 'Читання… {percent}%',

  // stories
  'The network does not say who this chat is with.':
    'Мережа не повідомляє, з ким цей чат.',

  // telegram
  'Telegram could not complete the request.':
    'Telegram не зміг виконати запит.',
  'Could not save the file.': 'Не вдалося зберегти файл.',

  // telegramWorker
  'Telegram is open in another tab': 'Telegram відкрито в іншій вкладці',

  // threadView
  'Its disappearing timer ran out; kept here':
    'Час зникнення минув; повідомлення збережено тут',
  expired: 'час минув',
  deleted: 'видалено',
  Starred: 'Із зіркою',
  edited: 'змінено',
  '{count} views': {
    one: '{count} перегляд',
    few: '{count} перегляди',
    many: '{count} переглядів',
    other: '{count} перегляду',
  },
  Forwarded: 'Переслано',
  'a hidden user': 'прихований користувач',
  'Go to the original message from {name}':
    'Перейти до оригінального повідомлення: {name}',
  'Forwarded from {name}': 'Переслано від: {name}',
  'Reply to {name}: {text}': 'Відповідь ({name}): {text}',
  'a message': 'повідомлення',
  'Hide earlier versions': 'Сховати попередні версії',
  'Edited · show the original': 'Змінено · показати оригінал',
  'Edited · show {count} earlier versions': {
    one: 'Змінено · показати {count} попередню версію',
    few: 'Змінено · показати {count} попередні версії',
    many: 'Змінено · показати {count} попередніх версій',
    other: 'Змінено · показати {count} попередньої версії',
  },
  'Earlier versions': 'Попередні версії',
  Translation: 'Переклад',
  'Translating…': 'Перекладається…',
  'This message could not be translated.':
    'Не вдалося перекласти це повідомлення.',
  'There is nothing to translate here.': 'Тут нічого перекладати.',
  'Custom emoji': 'Власний емодзі',
  '{what} (not shown in this app yet)':
    '{what} (ця програма ще не показує такого)',
  'Not sent: {reason}.': 'Не надіслано: {reason}.',
  'Retry sending': 'Надіслати ще раз',
  'Delete unsent message': 'Видалити ненадіслане повідомлення',
  'Unread messages': 'Непрочитані повідомлення',
  'Deselect message': 'Зняти вибір із повідомлення',
  'Select message': 'Вибрати повідомлення',
  'Loading messages': 'Завантаження повідомлень',
  'Loading messages…': 'Завантаження повідомлень…',
  'This group is end-to-end encrypted. The app cannot read such groups yet.':
    'Цю групу захищено наскрізним шифруванням. Програма ще не вміє читати таких груп.',
  'Could not load messages': 'Не вдалося завантажити повідомлення',
  'This chat is end-to-end encrypted. Its earlier messages are not on this device; new ones show here.':
    'Цей чат захищено наскрізним шифруванням. Попередніх повідомлень на цьому пристрої немає; нові з’являтимуться тут.',
  'No messages here yet': 'Тут ще немає повідомлень',
  'No messages yet': 'Повідомлень ще немає',
  'New messages': 'Нові повідомлення',
  'Earlier messages': 'Попередні повідомлення',
  'Scroll to newest messages': 'До найновіших повідомлень',
  'Loading newer messages…': 'Завантаження новіших повідомлень…',

  // overlays

  // deleted
  'Deleted messages cleared': 'Видалені повідомлення очищено',
  'Could not clear the deleted messages':
    'Не вдалося очистити видалені повідомлення',

  // duplicates
  'This account was already added; its login was renewed.':
    'Цей обліковий запис уже було додано; його вхід оновлено.',

  // effects
  '{emoji} rolling': '{emoji} котиться',
  'Play the effect again': 'Показати ефект ще раз',

  // linkPreviewView
  'Play {site} link here': 'Відтворити тут посилання {site}',

  // mp4Trim
  'This video cannot be trimmed here': 'Це відео не можна обрізати тут',

  // notices
  'New message': 'Нове повідомлення',

  // placesCalls
  'Location access is off for this app. Allow it in the settings, or pick a point on the map.':
    'Цій програмі не дозволено бачити місцезнаходження. Дозвольте це в налаштуваннях або виберіть точку на карті.',
  'Could not find where this device is. Pick a point on the map.':
    'Не вдалося визначити, де цей пристрій. Виберіть точку на карті.',

  // richText
  'Spoiler: tap to show': 'Спойлер: торкніться, щоб показати',

  // sendPreviewView
  'Send {count} photos and videos': {
    one: 'Надіслати {count} фото або відео',
    few: 'Надіслати {count} фото й відео',
    many: 'Надіслати {count} фото й відео',
    other: 'Надіслати {count} фото й відео',
  },
  'Send a photo': 'Надіслати фото',
  'Send {count} photos': {
    one: 'Надіслати {count} фото',
    few: 'Надіслати {count} фото',
    many: 'Надіслати {count} фото',
    other: 'Надіслати {count} фото',
  },
  'Send a video': 'Надіслати відео',
  'Send {count} videos': {
    one: 'Надіслати {count} відео',
    few: 'Надіслати {count} відео',
    many: 'Надіслати {count} відео',
    other: 'Надіслати {count} відео',
  },
  'Send a song': 'Надіслати пісню',
  'Send {count} songs': {
    one: 'Надіслати {count} пісню',
    few: 'Надіслати {count} пісні',
    many: 'Надіслати {count} пісень',
    other: 'Надіслати {count} пісні',
  },
  'Send a file': 'Надіслати файл',
  'Send {count} files': {
    one: 'Надіслати {count} файл',
    few: 'Надіслати {count} файли',
    many: 'Надіслати {count} файлів',
    other: 'Надіслати {count} файлу',
  },
  'Remove {file}': 'Прибрати: {file}',
  'Edit {file}': 'Редагувати: {file}',
  'Send as a file, nothing made smaller': 'Надіслати файлом, без зменшення',
  'Covered until a tap': 'Приховати, доки не торкнуться',
  'Once it is opened': 'Після відкриття',
  Caption: 'Підпис',

  // videoSizes
  'Video quality': 'Якість відео',

  // emoji
  'Smileys & People': 'Смайли й люди',
  'Animals & Nature': 'Тварини й природа',
  'Food & Drink': 'Їжа й напої',
  Activity: 'Дозвілля',
  'Travel & Places': 'Подорожі й місця',
  Objects: 'Предмети',
  Symbols: 'Символи',
  Flags: 'Прапори',

  // membersView
  Owner: 'Власник',

  // crash
  'The app closed unexpectedly': 'Програма несподівано закрилася',
  'The report is on this device only. It names places in the app, nothing from your chats.':
    'Звіт є лише на цьому пристрої. У ньому названо місця в програмі і нічого з ваших чатів.',
  'Copy the report': 'Копіювати звіт',

  // pictureLog
  'Pictures that failed: {count}': 'Помилки із зображеннями: {count}',
  'The list is on this device only. It has the time, the kind of failure and the network, nothing from your chats.':
    'Список є лише на цьому пристрої. У ньому час, вид помилки й мережа, і нічого з ваших чатів.',
  'Copy the report about pictures': 'Копіювати звіт про зображення',

  // outgoing
  'The app closed before it was sent':
    'Програму закрито, перш ніж це було надіслано',

  // profileView
  Media: 'Медіа',

  // rooms
  'Send music##may': 'Надсилати музику',

  // suggest
  Hashtags: 'Хештеги',

  // Servers made and run from the app.
  'New server': 'Новий сервер',
  'Groups of topics': 'Групи тем',
  'Delete topic': 'Видалити тему',
  'Delete server': 'Видалити сервер',
  'Server name': 'Назва сервера',
  'The server’s picture': 'Зображення сервера',
  'No picture': 'Без зображення',
  'What it is for': 'Для чого вона',
  'Posts, each with its own messages': 'Дописи, кожен зі своїми повідомленнями',
  'Voice (here only its messages)': 'Голосова (тут лише її повідомлення)',
  'Group of topics': 'Група тем',
  'What may be written in it': 'Що в ній можна писати',
  'No groups yet': 'Груп ще немає',
  'The topics of a deleted group stay.': 'Теми видаленої групи залишаються.',
  'New group’s name': 'Назва нової групи',
  'Name of the group {name}': 'Назва групи {name}',
  'Delete {name} with all that is written in it? It goes for everyone, and cannot be brought back.':
    'Видалити {name} з усім, що там написано? Тема зникне для всіх, і повернути її не можна.',
  'Delete {name} with all its topics and messages? It goes for everyone in it, and cannot be brought back.':
    'Видалити {name} з усіма темами й повідомленнями? Сервер зникне для всіх, і повернути його не можна.',

  // rooms
  '30 minutes': '30 хвилин',
  '6 hours': '6 годин',
  '12 hours': '12 годин',

  // roomsView
  'No links yet': 'Посилань ще немає',
  'How many may come': 'Скільки людей може прийти',
  'Any number': 'Скільки завгодно',

  // topicsView
  'Voice##topic': 'Голосова',

  // main
  'Audio file': 'Аудіофайл',

  // mediaFacts
  'The file did not open.': 'Файл не відкрився.',

  // files that play
  'Open {file}': 'Відкрити {file}',
  'Open in another app': 'Відкрити в іншому застосунку',
  'No app on this device opens this file.':
    'На цьому пристрої жоден застосунок не відкриває цей файл.',
  'Getting it ready to play… {percent}%': 'Готуємо до відтворення… {percent}%',
  'Only the sound plays here.': 'Тут відтворюється лише звук.',
  "This file doesn't play here.": 'Цей файл тут не відтворюється.',

  // who, whoView
  'Profile of {name}': 'Профіль: {name}',
  'View profile': 'Відкрити профіль',
  'The network does not say who this is.': 'Мережа не каже, хто це.',
  'The network does not say who {name} is, so there is no profile.':
    'Мережа не каже, хто це ({name}), тож профілю немає.',
  'The network tells no more about them.':
    'Більше мережа про цю людину не розповідає.',

  // stories, storyPlaces
  'These stories are over.': 'Ці історії вже закінчилися.',
  'Stories above the chat list': 'Історії над списком чатів',
  'A bar with everyone who has stories. Off, a ring round someone’s picture shows they have some, and their profile has them.':
    'Рядок з усіма, хто має історії. Якщо вимкнено, історії видно з кільця навколо фото, і вони є в профілі людини.',
  'Your stories: {account}': 'Ваші історії: {account}',
  'Story, {time}': 'Історія, {time}',

  // writer, overlays: a chat of several own accounts
  'Write as': 'Писати як',
  'Write as {account}': 'Писати як {account}',
  'May not write here': 'Не може тут писати',
  'As {account}': 'Як {account}',
  'As all my accounts in it': 'Як усі мої акаунти в ньому',

  // shownChat
  'Not answered yet · {count}': 'Ще без відповіді · {count}',
  'Not answered yet': 'Ще без відповіді',
  // Whom somebody never answered wrote to, of several own accounts.
  'To {account}': 'Для {account}',
  'People you never answered. They do not notify, and are not told anything. Answer one, and the chat is among the others.':
    'Люди, яким ви ще не відповідали. Сповіщень від них немає, і їм нічого не повідомляють. Дайте відповідь — і чат буде серед інших.',
  'Show in chats': 'Показувати серед чатів',
  'Show {title} in chats': 'Показувати {title} серед чатів',
  'Delete the chat with {title}': 'Видалити чат із {title}',
  'Nobody waits here': 'Тут нікого немає',
  'Hide chats nobody wrote in': 'Ховати чати, де ніхто не писав',
  '“You are now friends”, “joined Telegram” and other lines a network writes by itself. The chat comes back with the first message; until then the search and Contacts find it.':
    '«Ви тепер друзі», «тепер у Telegram» та інші рядки, які мережа пише сама. Чат повернеться з першим повідомленням; доти його знайдуть пошук і Контакти.',
  'Put people I never answered aside': 'Відкладати тих, кому я не відповідаю',
  'They wait under “Not answered yet” over the chats of their network, without a number or a notification. People in your contacts stay in the list. Other networks do not say whether you ever answered.':
    'Вони чекають у «Ще без відповіді» над чатами своєї мережі, без числа й сповіщення. Люди з ваших контактів лишаються у списку. Інші мережі не кажуть, чи ви колись відповідали.',
  'Shared posts and stories don’t notify':
    'Без сповіщень про поширені дописи й історії',
  'In private chats: a post, a story, a link or a forwarded message without a word of their own. The chat stays in the list, without a number.':
    'В особистих чатах: допис, історія, посилання чи переслане повідомлення без жодного власного слова. Чат лишається у списку, без числа.',
}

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
  None: 'Немає',
  'What may be written in it': 'Що в ній можна писати',
  'No groups yet': 'Груп ще немає',
  Delete: 'Видалити',
  'The topics of a deleted group stay.': 'Теми видаленої групи залишаються.',
  'New group’s name': 'Назва нової групи',
  Add: 'Додати',
  Voice: 'Голосова',
  'Delete {name} with all that is written in it? It goes for everyone, and cannot be brought back.': 'Видалити {name} з усім, що там написано? Тема зникне для всіх, і повернути її не можна.',
  'Delete {name} with all its topics and messages? It goes for everyone in it, and cannot be brought back.': 'Видалити {name} з усіма темами й повідомленнями? Сервер зникне для всіх, і повернути його не можна.',
}

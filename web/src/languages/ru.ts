/**
 * Russian. Written by a machine: a speaker has to read it before it is
 * called good (docs/plans/languages.md).
 */
import type { Words } from '../words'

export const words: Words = {
  // What many places say.
  Cancel: 'Отмена',
  Close: 'Закрыть',
  Stop: 'Остановить',
  Remove: 'Убрать',
  'Loading…': 'Загрузка…',
  From: 'С',
  Until: 'До',
  Password: 'Пароль',

  // The language itself.
  Language: 'Язык',
  'Only a part of the app is in this language yet; the rest is in English.':
    'На этом языке пока только часть приложения, остальное — на английском.',
  'This language could not be loaded.': 'Не удалось загрузить этот язык.',

  // The app lock.
  '{count} s': '{count} с',
  '{count} min': '{count} мин',
  'A PIN is 4 to 12 digits.': 'PIN-код — это от 4 до 12 цифр.',
  'The two are not the same.': 'PIN-коды не совпадают.',
  'Too many wrong tries. Wait {time}.':
    'Слишком много неверных попыток. Подождите {time}.',
  'That is not the code.': 'Это не тот код.',
  'That is not the PIN.': 'Это не тот PIN-код.',
  'Wait {time} before the next try.':
    'Подождите {time} перед следующей попыткой.',
  'App locked': 'Приложение заблокировано',
  Locked: 'Заблокировано',
  'The saved lock cannot be read, so the app stays shut. Nothing was deleted. The only way in is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost.':
    'Сохранённую блокировку не удаётся прочитать, поэтому приложение остаётся закрытым. Ничего не удалено. Войти можно, только если самостоятельно удалить данные приложения на этом устройстве: тогда оно выйдет из аккаунтов, а то, что есть только здесь, например сохранённые удалённые сообщения, будет потеряно.',
  'Recovery code': 'Код восстановления',
  PIN: 'PIN-код',
  Unlock: 'Разблокировать',
  'Use fingerprint': 'Отпечаток пальца',
  'Use the PIN': 'Ввести PIN-код',
  'Forgot the PIN?': 'Забыли PIN-код?',
  'The code was shown when the lock was made. It opens the app and takes the lock away; nothing is deleted. Without the PIN and the code the only way left is to delete the app’s data on this device yourself: that logs it out, and what is only here, such as kept deleted messages, is lost.':
    'Код был показан при создании блокировки. Он открывает приложение и отключает блокировку; ничего не удаляется. Без PIN-кода и этого кода остаётся только самостоятельно удалить данные приложения на этом устройстве: тогда оно выйдет из аккаунтов, а то, что есть только здесь, например сохранённые удалённые сообщения, будет потеряно.',
  'As soon as I leave the app': 'Как только я выхожу из приложения',
  'After 1 minute': 'Через 1 минуту',
  'After 5 minutes': 'Через 5 минут',
  'After 1 hour': 'Через 1 час',
  'Only at the start and by hand': 'Только при запуске и вручную',
  'App lock': 'Блокировка приложения',
  'Write this recovery code down and keep it away from this device. It is the only way in when you forget the PIN, and it is not shown again.':
    'Запишите этот код восстановления и храните его отдельно от устройства. Если вы забудете PIN-код, войти можно будет только с ним, и больше он показан не будет.',
  'I wrote it down, turn the lock on': 'Код записан, включить блокировку',
  'New PIN': 'Новый PIN-код',
  'New PIN again': 'Новый PIN-код ещё раз',
  'Save PIN': 'Сохранить PIN-код',
  'Turn off': 'Отключить',
  'A PIN keeps out someone who picks up this device. It does not encrypt the files on it, and while it is locked, notifications say only that there is a new message.':
    'PIN-код не впустит того, кто возьмёт это устройство в руки. Файлы на нём он не шифрует. Пока приложение заблокировано, уведомления сообщают только о том, что есть новое сообщение.',
  'Set a PIN': 'Установить PIN-код',
  'Lock##when': 'Блокировать',
  'Open with fingerprint': 'Открывать отпечатком пальца',
  'Show names and text in notifications while locked':
    'Показывать имена и текст в уведомлениях, пока заблокировано',
  'Lock now': 'Заблокировать сейчас',
  'Turn the lock off': 'Отключить блокировку',

  // What loads by itself.
  Always: 'Всегда',
  'Not on mobile data': 'Не через мобильный интернет',
  Never: 'Никогда',
  'Load photos by themselves': 'Загружать фото автоматически',
  'Load GIFs by themselves': 'Загружать GIF автоматически',
  'Everything else loads when you tap it.':
    'Остальное загружается, когда вы его коснётесь.',

  // Saving a chat to files.
  'The files could not be written to that folder.':
    'Не удалось записать файлы в эту папку.',
  '{count} messages': {
    one: '{count} сообщение',
    few: '{count} сообщения',
    many: '{count} сообщений',
    other: '{count} сообщения',
  },
  '{count} files': {
    one: '{count} файл',
    few: '{count} файла',
    many: '{count} файлов',
    other: '{count} файла',
  },
  'All messages of “{title}” go to a new folder in the one you pick. No other chat is saved.':
    'Все сообщения чата «{title}» будут сохранены в новой папке внутри той, которую вы выберете. Другие чаты не сохраняются.',
  'With photos, videos and files': 'С фото, видео и файлами',
  'The files are not encrypted: anyone who opens the folder can read them. A long chat takes a while, as it is loaded page by page. Self-destructing media you did not open is left out.':
    'Файлы не зашифрованы: их может прочитать любой, кто откроет папку. Длинный чат сохраняется не сразу, так как загружается по частям. Самоуничтожающиеся медиа, которые вы не открывали, не сохраняются.',
  'Choose a folder': 'Выбрать папку',
  'Saving: {what}…': 'Сохранение: {what}…',
  'Saved {what} to the folder you picked.':
    'Сохранено в выбранной папке: {what}.',
  'Saved {what} to {folder}.': 'Сохранено в {folder}: {what}.',
  '{count} files could not be loaded; the messages say which.': {
    one: 'Не удалось загрузить {count} файл; в сообщениях указано, какой именно.',
    few: 'Не удалось загрузить {count} файла; в сообщениях указано, какие именно.',
    many: 'Не удалось загрузить {count} файлов; в сообщениях указано, какие именно.',
    other:
      'Не удалось загрузить {count} файла; в сообщениях указано, какие именно.',
  },
  'Save chat to files': 'Сохранить чат в файлы',
  'Stop saving': 'Остановить сохранение',
  'Close saving': 'Закрыть сохранение',

  // How the app looks.
  Sea: 'Море',
  Forest: 'Лес',
  Plum: 'Слива',
  Brick: 'Кирпич',
  Slate: 'Сланец',
  Mist: 'Туман',
  Meadow: 'Луг',
  Dusk: 'Сумерки',
  Sand: 'Песок',
  'Black and white': 'Чёрное и белое',
  Small: 'Мелкий',
  'Usual##text size': 'Обычный',
  Large: 'Крупный',
  Larger: 'Крупнее',
  Largest: 'Самый крупный',
  'This picture could not be read.': 'Не удалось прочитать это изображение.',
  'This picture could not be used.': 'Не удалось использовать это изображение.',
  Look: 'Внешний вид',
  'Night mode': 'Ночной режим',
  'By hand': 'Вручную',
  'As this device has it': 'Как на этом устройстве',
  'At night': 'Ночью',
  'Text size': 'Размер текста',
  Colours: 'Цвета',
  'Usual##colours': 'Обычные',
  Background: 'Фон',
  Plain: 'Без рисунка',
  'My picture': 'Моё изображение',
  'Choose a picture': 'Выбрать изображение',
  'Background picture': 'Изображение фона',
  'Only on this device; nobody else sees it.':
    'Только на этом устройстве; больше никто этого не видит.',
  'Chat theme': 'Тема чата',
  'Usual##chat theme': 'Обычная',
  'Both of you see it.': 'Её видите вы оба.',

  // Proxies.
  'Enter the address of the proxy.': 'Введите адрес прокси.',
  'The address must be numbers, such as 192.0.2.1. Look the name up first.':
    'Адрес должен состоять из чисел, например 192.0.2.1. Сначала узнайте адрес по имени.',
  'The port is a number from 1 to 65535.': 'Порт — это число от 1 до 65535.',
  'Enter the secret of the proxy.': 'Введите секрет прокси.',
  'The network answered something unexpected.':
    'Сеть ответила что-то неожиданное.',
  'It works: the answer took {count} ms.':
    'Работает: ответ пришёл за {count} мс.',
  'The address was found.': 'Адрес найден.',
  "{network}'s own": 'Собственный, {network}',
  Kind: 'Тип',
  Address: 'Адрес',
  'Look up the name?': 'Узнать адрес по имени?',
  'Your DNS server will learn that you look for {server}.':
    'Ваш DNS-сервер узнает, что вы ищете {server}.',
  'Look up': 'Узнать',
  'Look up its address': 'Узнать адрес',
  Port: 'Порт',
  Secret: 'Секрет',
  'User name': 'Имя пользователя',
  'Save and use': 'Сохранить и использовать',
  'Go without a proxy?': 'Отключить прокси?',
  'Without a proxy {network} sees your own address, and your provider sees that you use {network}.':
    'Без прокси {network} видит ваш настоящий адрес, а ваш провайдер видит, что вы пользуетесь {network}.',
  'Go without': 'Отключить прокси',
  Proxies: 'Прокси',
  'No proxy': 'Без прокси',
  'Try##a proxy': 'Проверить',
  'Try {proxy}': 'Проверить {proxy}',
  'Remove {proxy}': 'Убрать {proxy}',
  'Add a proxy': 'Добавить прокси',
  'Proxy for {network}': 'Прокси для {network}',
  'Close proxies': 'Закрыть список прокси',
  "For all your {network} accounts, and for {network} only: other networks, maps, links and a phone's push service go without it. While the proxy does not answer, {network} stays offline. That was checked on Linux, connection by connection, and not yet on a phone.":
    'Для всех ваших аккаунтов {network} и только для {network}: другие сети, карты, ссылки и служба push-уведомлений телефона работают без него. Пока прокси не отвечает, {network} остаётся офлайн. Это проверено на Linux, соединение за соединением, но ещё не на телефоне.',

  // The panels of an account.
  Back: 'Назад',
  Save: 'Сохранить',
  Continue: 'Продолжить',
  'Are you sure?': 'Вы уверены?',
  'Nobody was found.': 'Никого не найдено.',
  'Settings of {account}': 'Настройки: {account}',
  'Close account settings': 'Закрыть настройки аккаунта',
  'Name and username': 'Имя и имя пользователя',
  Privacy: 'Конфиденциальность',
  'Disappearing messages in new chats': 'Исчезающие сообщения в новых чатах',
  'Blocked people': 'Заблокированные люди',
  Spam: 'Спам',
  Devices: 'Устройства',
  'Password and login e-mail': 'Пароль и почта для входа',
  Passkeys: 'Ключи доступа',
  Storage: 'Хранилище',

  // Days and timers.
  'today at {time}': 'сегодня в {time}',
  'Off##timer': 'Выключено',
  '{count} years': {
    one: '{count} год',
    few: '{count} года',
    many: '{count} лет',
    other: '{count} года',
  },
  '{count} months': {
    one: '{count} месяц',
    few: '{count} месяца',
    many: '{count} месяцев',
    other: '{count} месяца',
  },
  '{count} weeks': {
    one: '{count} неделя',
    few: '{count} недели',
    many: '{count} недель',
    other: '{count} недели',
  },
  '{count} days': {
    one: '{count} день',
    few: '{count} дня',
    many: '{count} дней',
    other: '{count} дня',
  },
  '{count} hours': {
    one: '{count} час',
    few: '{count} часа',
    many: '{count} часов',
    other: '{count} часа',
  },
  '{count} minutes': {
    one: '{count} минута',
    few: '{count} минуты',
    many: '{count} минут',
    other: '{count} минуты',
  },
  '{count} seconds': {
    one: '{count} секунда',
    few: '{count} секунды',
    many: '{count} секунд',
    other: '{count} секунды',
  },
  'Delete messages after': 'Удалять сообщения через',
  'For chats that begin from now on, for everyone in them. This app keeps what it received.':
    'Для чатов, которые начнутся с этого момента, и для всех их участников. Это приложение хранит то, что получило.',

  // Devices.
  'Unknown device': 'Неизвестное устройство',
  'This app': 'Это приложение',
  'Last used {when}': 'Последняя активность: {when}',
  'logged in {day}': 'вход: {day}',
  'Not confirmed yet. If this was not you, log it out and change your password.':
    'Ещё не подтверждено. Если это были не вы, завершите этот сеанс и смените пароль.',
  'Log out': 'Выйти',
  'Log out {device}': 'Выйти на устройстве {device}',
  'Log out {device}? It will have to log in again to use this account.':
    'Выйти из аккаунта на устройстве «{device}»? Чтобы пользоваться им дальше, там придётся войти снова.',
  '{device} loses this account at once, with anything not sent from it and its secret chats. This cannot be taken back. Log it out?':
    'Устройство «{device}» сразу потеряет этот аккаунт вместе с неотправленным и секретными чатами. Отменить это нельзя. Выйти?',
  'The other device shows a QR code when it logs in. Scan it with any QR reader and put the link it holds here. Whoever has that link gets into the account, so use only one from your own device.':
    'При входе другое устройство показывает QR-код. Отсканируйте его любым сканером и вставьте сюда ссылку из него. Кто имеет эту ссылку, тот получит доступ к аккаунту, поэтому используйте только ссылку со своего устройства.',
  'Login link': 'Ссылка для входа',
  'Let it in': 'Разрешить вход',
  'The device that shows this code will read and write everything in this account. Is it yours?':
    'Устройство, которое показывает этот код, сможет читать и писать всё в этом аккаунте. Оно ваше?',
  'Log in a new device': 'Войти на новом устройстве',
  'Log out all other devices': 'Выйти на всех других устройствах',
  'Log out every device but this one?':
    'Выйти на всех устройствах, кроме этого?',
  'All of them lose this account at once, with anything not sent from them and their secret chats. This cannot be taken back. Log them all out?':
    'Все они сразу потеряют этот аккаунт вместе с неотправленным и секретными чатами. Отменить это нельзя. Выйти на всех?',
  'Log out all': 'Выйти на всех',
  'Unused devices': 'Неиспользуемые устройства',
  'Log out after': 'Выходить через',

  // The own details.
  Name: 'Имя',
  'Last name': 'Фамилия',
  'A name has at most {limit} characters.':
    'В имени может быть не больше {limit} символов.',
  'Save the name': 'Сохранить имя',
  Username: 'Имя пользователя',
  'Whoever knows it finds this account without its number. Leave it empty to have none.':
    'Кто его знает, найдёт этот аккаунт без номера. Оставьте поле пустым, если оно вам не нужно.',
  'Whoever knows it finds this account without its number, at {link}. Leave it empty to have none.':
    'Кто его знает, найдёт этот аккаунт без номера по адресу {link}. Оставьте поле пустым, если оно вам не нужно.',
  'Save the username': 'Сохранить имя пользователя',
  'Give up the username {username}? Anyone may take it then.':
    'Отказаться от имени пользователя {username}? Тогда его сможет занять кто угодно.',
  'Give it up': 'Отказаться',
  Birthday: 'День рождения',
  Day: 'День',
  Month: 'Месяц',
  'Year (may be left out)': 'Год (необязательно)',
  'Remove the birthday': 'Убрать день рождения',
  'Save the birthday': 'Сохранить день рождения',
  'Colour of the name': 'Цвет имени',
  'Colour {number}': 'Цвет {number}',
  Number: 'Номер',
  'It is changed in the network’s own app: a mistake there would lose the account.':
    'Его меняют в собственном приложении сети: из-за ошибки можно потерять аккаунт.',

  // Who may see and reach the account.
  'Last seen': 'Время последнего посещения',
  'Online now': 'Сейчас онлайн',
  'Profile photo': 'Фото профиля',
  Bio: 'О себе',
  'Phone number': 'Номер телефона',
  'Finding you by your number': 'Поиск вас по номеру',
  'Your name on forwarded messages': 'Ваше имя в пересланных сообщениях',
  'Writing to you first': 'Кто может написать вам первым',
  Calls: 'Звонки',
  'Adding you to groups': 'Добавление вас в группы',
  'Voice and video messages': 'Голосовые и видеосообщения',
  'Read receipts': 'Отчёты о прочтении',
  Stories: 'Истории',
  Everyone: 'Все',
  Contacts: 'Контакты',
  Nobody: 'Никто',
  'Always allowed': 'Всегда разрешено',
  'Never allowed': 'Никогда не разрешено',
  'No one is named.': 'Никто не указан.',
  'Remove {person}': 'Убрать: {person}',
  'Name someone': 'Добавить исключение',
  'Name, username or number': 'Имя, имя пользователя или номер',
  Find: 'Найти',
  Found: 'Найдено',
  'Always##allowed': 'Всегда',
  'Never##allowed': 'Никогда',
  'Always allow {person}': 'Всегда разрешать: {person}',
  'Never allow {person}': 'Никогда не разрешать: {person}',
  'No one is blocked.': 'Никто не заблокирован.',
  'They cannot write to you, call you or see when you were last here.':
    'Они не могут писать вам, звонить и видеть, когда вы были здесь в последний раз.',
  Unblock: 'Разблокировать',
  'Unblock {person}': 'Разблокировать: {person}',
  'Show more': 'Показать ещё',

  // Storage.
  Photos: 'Фото',
  Videos: 'Видео',
  Music: 'Музыка',
  Files: 'Файлы',
  'Small pictures and stickers': 'Маленькие изображения и стикеры',
  Other: 'Другое',
  Everything: 'Всё',
  'Unused for 3 days': 'Не использованное 3 дня',
  'Unused for a week': 'Не использованное неделю',
  'Unused for a month': 'Не использованное месяц',
  '{what}: the files are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here.':
    '{what}: файлы будут удалены с этого устройства и загружены снова, когда вы их откроете. Сообщения останутся, как и всё, что есть только здесь.',
  '{what}: the files not opened lately are deleted from this device and loaded again when you open them. Messages stay, and so does everything that is only here.':
    '{what}: файлы, которые давно не открывали, будут удалены с этого устройства и загружены снова, когда вы их откроете. Сообщения останутся, как и всё, что есть только здесь.',
  Clear: 'Очистить',
  'Clear##what': 'Что очищать',
  'Clear {what}': 'Очистить: {what}',
  '{files} of files that can be loaded again, {messages} of messages.':
    '{files} — файлы, которые можно загрузить снова, {messages} — сообщения.',
  'Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs ({size}).':
    'Очистка никогда не удаляет то, что есть только на этом устройстве: сохранённые удалённые сообщения, сохранённые самоуничтожающиеся медиа и ваши песни ({size}).',
  'Clearing never deletes what is only on this device: deleted messages that were kept, saved self-destructing media and your songs.':
    'Очистка никогда не удаляет то, что есть только на этом устройстве: сохранённые удалённые сообщения, сохранённые самоуничтожающиеся медиа и ваши песни.',
  'Clear all files': 'Очистить все файлы',
  'All chats': 'Все чаты',
  'By kind': 'По типу',
  'By chat': 'По чатам',
  'Nothing.': 'Ничего.',

  // The password, the e-mail addresses and the passkeys.
  'If you forget it and have no recovery address, the account can be lost for good. Have you written it down?':
    'Если вы его забудете и у вас нет адреса для восстановления, аккаунт можно потерять навсегда. Вы его записали?',
  'New password': 'Новый пароль',
  'The same again': 'Ещё раз',
  'Hint, seen by whoever logs in': 'Подсказка, её видит каждый, кто входит',
  'It is asked after the login code on every new device. The recovery address gets a code if you forget it.':
    'Его спрашивают после кода для входа на каждом новом устройстве. Если вы его забудете, код придёт на адрес для восстановления.',
  'Recovery e-mail': 'Почта для восстановления',
  'Set password': 'Установить пароль',
  'Set the password without a recovery address? Nobody can bring it back then.':
    'Установить пароль без адреса для восстановления? Тогда его никто не сможет восстановить.',
  'Set this password? Every new login will ask for it.':
    'Установить этот пароль? Его будут спрашивать при каждом новом входе.',
  'The old password stops working at once.':
    'Старый пароль сразу перестанет действовать.',
  'Password now': 'Текущий пароль',
  'Change password': 'Изменить пароль',
  'Change the password? Every new login will ask for the new one.':
    'Изменить пароль? При каждом новом входе будут спрашивать новый.',
  'Without it, whoever can read your login code gets into the account.':
    'Без него в аккаунт попадёт любой, кто может прочитать ваш код для входа.',
  'Turn the password off?': 'Отключить пароль?',
  'The login code alone will open the account. Turn it off?':
    'Для входа будет достаточно одного кода. Отключить?',
  'A code goes to the new address. Until it is confirmed, the old one stays.':
    'На новый адрес придёт код. Пока он не подтверждён, действует старый.',
  'Send the code': 'Отправить код',
  'Use {email} to recover the password?':
    'Восстанавливать пароль через {email}?',
  'Whoever reads {email} can replace the password. Is the address right, and yours?':
    'Кто читает {email}, тот может заменить пароль. Адрес верный и ваш?',
  'A code went to the recovery address. With it you can set a new password.':
    'На адрес для восстановления отправлен код. С ним можно установить новый пароль.',
  'A code went to {to}. With it you can set a new password.':
    'Код отправлен на {to}. С ним можно установить новый пароль.',
  Code: 'Код',
  'Set the new password': 'Установить новый пароль',
  'Replace the forgotten password with this one?':
    'Заменить забытый пароль на этот?',
  'Login codes go to this address. The old one works until the new one is confirmed.':
    'На этот адрес приходят коды для входа. Старый действует, пока новый не подтверждён.',
  'New login e-mail': 'Новая почта для входа',
  'Change the login e-mail to {email}?': 'Изменить почту для входа на {email}?',
  'Without {email} you may not be able to log in again. Is the address right, and yours?':
    'Без {email} вы, возможно, не сможете войти снова. Адрес верный и ваш?',
  'A code went to the new address. The login e-mail changes once you enter it.':
    'На новый адрес отправлен код. Почта для входа изменится, как только вы его введёте.',
  'A code went to {to}. The login e-mail changes once you enter it.':
    'Код отправлен на {to}. Почта для входа изменится, как только вы его введёте.',
  Confirm: 'Подтвердить',
  'Enter the code sent to the address.': 'Введите код, отправленный на адрес.',
  'Enter the code sent to {to}.': 'Введите код, отправленный на {to}.',
  'The password is on.': 'Пароль включён.',
  'The password is on. Hint: {hint}': 'Пароль включён. Подсказка: {hint}',
  'There is no password: the login code alone opens the account.':
    'Пароля нет: для входа достаточно одного кода.',
  'Change recovery e-mail': 'Изменить почту для восстановления',
  'Add recovery e-mail': 'Добавить почту для восстановления',
  'Forgot password?': 'Забыли пароль?',
  'Send a code to the recovery address?':
    'Отправить код на адрес для восстановления?',
  'Set a password': 'Установить пароль',
  'It has no recovery address: if you forget it, nobody can bring it back.':
    'Адреса для восстановления нет: если вы забудете пароль, его никто не сможет восстановить.',
  'The recovery address {to} waits for its code.':
    'Адрес для восстановления {to} ждёт кода.',
  'Enter the code': 'Ввести код',
  'Drop the address': 'Убрать адрес',
  'Login e-mail': 'Почта для входа',
  None: 'Нет',
  'Change login e-mail': 'Изменить почту для входа',
  'This account has no passkeys. They are added in the network’s own app.':
    'У этого аккаунта нет ключей доступа. Их добавляют в собственном приложении сети.',
  'Each opens the account without a code. New ones are added in the network’s own app.':
    'Каждый открывает аккаунт без кода. Новые добавляют в собственном приложении сети.',
  'Added {day}': 'Добавлен {day}',
  'last used {day}': 'последнее использование: {day}',
  'never used': 'не использовался',
  'Remove the passkey {name}?': 'Убрать ключ доступа «{name}»?',
  'It will not open the account any more, and cannot be put back from here. Remove it?':
    'Он больше не будет открывать аккаунт, и вернуть его отсюда нельзя. Убрать?',
  'Remove the passkey {name}': 'Убрать ключ доступа {name}',

  // The switch for being seen online.
  'Show when you’re online': 'Показывать, когда вы онлайн',
  'On##switch': 'Включено',
  'Off##switch': 'Выключено',
  'People you follow and anyone you message see when you are online or last were. Turned off, you do not see it of others either.':
    'Люди, на которых вы подписаны, и все, кому вы пишете, видят, когда вы онлайн или были в последний раз. Если выключить, вы тоже не увидите этого у других.',
  'Ghost mode is on in this app, so it does not show you as online.':
    'В этом приложении включён режим призрака, поэтому оно не показывает, что вы онлайн.',

  // Spam.
  'Nothing is held as spam.': 'В спаме ничего нет.',
  '“Not spam” puts a chat back in the chat list. Whoever is in it can write to you again.':
    '«Не спам» возвращает чат в список чатов. Его участники снова смогут вам писать.',
  'Not spam': 'Не спам',
  '{chat} is not spam': '{chat} — не спам',
}

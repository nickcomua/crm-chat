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
}

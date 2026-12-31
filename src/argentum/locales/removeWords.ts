/**
 * One word for removing something: Remove. Ours.
 *
 * RapidRAW calls it Inpainting, Generative Replace, AI Edit and Inpaint
 * Selection. Here the button, the choice on a mask and a new name say Remove,
 * in each language, and the switch says what it does.
 */

import i18n from 'i18next';

/** Per language: Remove, Adjust, the switch and its tooltip, then the lines around them. */
const WORDS: Record<string, string[]> = {
  en: [
    'Remove',
    'Adjust',
    'Fill from the surroundings',
    'On: filled from the surrounding pixels, quickly. Off: the AI service fills it from your description.',
    'Reset Retouch',
    'Only filling from the surroundings is available. Start your AI service.',
    'Remove objects on this computer',
    'No AI masks, lens blur or AI removal in the UI',
    'Existing removals still show',
    'Free advanced removal with your own AI service',
  ],
  ca: [
    'Eliminar',
    'Ajustar',
    "Omplir amb l'entorn",
    "Activat: s'omple amb els píxels del voltant, ràpidament. Desactivat: el servei d'IA l'omple segons la teva descripció.",
    'Restablir el retoc',
    "Només es pot omplir amb l'entorn. Inicia el teu servei d'IA.",
    'Eliminar objectes en aquest ordinador',
    "Sense màscares d'IA, desenfocament de lent ni eliminació amb IA a la interfície",
    'Les eliminacions existents es continuen mostrant',
    "Eliminació avançada gratuïta amb el teu propi servei d'IA",
  ],
  cs: [
    'Odstranit',
    'Upravit',
    'Vyplnit z okolí',
    'Zapnuto: rychle se vyplní z okolních pixelů. Vypnuto: služba AI vyplní podle vašeho popisu.',
    'Obnovit retuš',
    'K dispozici je jen vyplnění z okolí. Spusťte svou službu AI.',
    'Odstraňování objektů v tomto počítači',
    'Bez AI masek, rozostření objektivu a odstraňování pomocí AI v rozhraní',
    'Stávající odstranění se dál zobrazují',
    'Bezplatné pokročilé odstraňování vlastní službou AI',
  ],
  de: [
    'Entfernen',
    'Anpassen',
    'Aus der Umgebung füllen',
    'Ein: schnell mit den umliegenden Pixeln gefüllt. Aus: Der KI-Dienst füllt nach deiner Beschreibung.',
    'Retusche zurücksetzen',
    'Nur das Füllen aus der Umgebung ist verfügbar. Starte deinen KI-Dienst.',
    'Objekte auf diesem Computer entfernen',
    'Keine KI-Masken, Objektivunschärfe oder KI-Entfernung in der Oberfläche',
    'Vorhandene Entfernungen werden weiterhin angezeigt',
    'Kostenloses erweitertes Entfernen mit eigenem KI-Dienst',
  ],
  es: [
    'Eliminar',
    'Ajustar',
    'Rellenar con el entorno',
    'Activado: se rellena rápido con los píxeles de alrededor. Desactivado: el servicio de IA rellena según tu descripción.',
    'Restablecer retoque',
    'Solo se puede rellenar con el entorno. Inicia tu servicio de IA.',
    'Eliminar objetos en este ordenador',
    'Sin máscaras de IA, desenfoque de lente ni eliminación con IA en la interfaz',
    'Las eliminaciones existentes se siguen mostrando',
    'Eliminación avanzada gratuita con tu propio servicio de IA',
  ],
  fr: [
    'Supprimer',
    'Régler',
    'Remplir avec les alentours',
    "Activé : rempli rapidement avec les pixels voisins. Désactivé : le service d'IA remplit d'après votre description.",
    'Réinitialiser les retouches',
    "Seul le remplissage avec les alentours est disponible. Démarrez votre service d'IA.",
    "Suppression d'objets sur cet ordinateur",
    "Aucun masque IA, flou d'objectif ni suppression par IA dans l'interface",
    'Les suppressions existantes restent affichées',
    "Suppression avancée gratuite avec votre propre service d'IA",
  ],
  it: [
    'Rimuovi',
    'Regola',
    'Riempi dai dintorni',
    'Attivo: riempito rapidamente con i pixel circostanti. Disattivo: il servizio IA riempie secondo la tua descrizione.',
    'Ripristina ritocco',
    'È disponibile solo il riempimento dai dintorni. Avvia il tuo servizio IA.',
    'Rimozione di oggetti su questo computer',
    "Nessuna maschera IA, sfocatura obiettivo o rimozione IA nell'interfaccia",
    'Le rimozioni esistenti restano visibili',
    'Rimozione avanzata gratuita con il tuo servizio IA',
  ],
  ja: [
    '削除',
    '調整',
    '周囲の画素で塗る',
    'オン：周囲の画素ですばやく塗ります。オフ：AIサービスが説明文に沿って塗ります。',
    'レタッチをリセット',
    '周囲の画素で塗ることだけができます。AIサービスを起動してください。',
    'このコンピューターで不要物を削除',
    'AIマスク、レンズぼかし、AIによる削除は表示されません',
    '既存の削除はそのまま表示されます',
    '自分のAIサービスで高度な削除を無料で利用',
  ],
  ko: [
    '제거',
    '조정',
    '주변 픽셀로 채우기',
    '켬: 주변 픽셀로 빠르게 채웁니다. 끔: AI 서비스가 설명에 따라 채웁니다.',
    '리터치 초기화',
    '주변 픽셀로 채우기만 사용할 수 있습니다. AI 서비스를 시작하세요.',
    '이 컴퓨터에서 개체 제거',
    'AI 마스크, 렌즈 흐림, AI 제거가 화면에 표시되지 않습니다',
    '기존 제거는 그대로 표시됩니다',
    '내 AI 서비스로 고급 제거 무료 사용',
  ],
  nl: [
    'Verwijderen',
    'Aanpassen',
    'Vullen vanuit de omgeving',
    'Aan: snel gevuld met de omliggende pixels. Uit: de AI-dienst vult volgens je beschrijving.',
    'Retoucheren herstellen',
    'Alleen vullen vanuit de omgeving is beschikbaar. Start je AI-dienst.',
    'Objecten verwijderen op deze computer',
    'Geen AI-maskers, lensvervaging of AI-verwijdering in de interface',
    'Bestaande verwijderingen blijven zichtbaar',
    'Gratis geavanceerd verwijderen met je eigen AI-dienst',
  ],
  pl: [
    'Usuń',
    'Dostosuj',
    'Wypełnij z otoczenia',
    'Włączone: szybkie wypełnienie okolicznymi pikselami. Wyłączone: usługa AI wypełnia według Twojego opisu.',
    'Resetuj retusz',
    'Dostępne jest tylko wypełnianie z otoczenia. Uruchom swoją usługę AI.',
    'Usuwanie obiektów na tym komputerze',
    'Bez masek AI, rozmycia obiektywu i usuwania przez AI w interfejsie',
    'Istniejące usunięcia są nadal widoczne',
    'Bezpłatne zaawansowane usuwanie z własną usługą AI',
  ],
  pt: [
    'Remover',
    'Ajustar',
    'Preencher com o entorno',
    'Ligado: preenchido rapidamente com os pixels ao redor. Desligado: o serviço de IA preenche conforme a sua descrição.',
    'Redefinir retoque',
    'Só é possível preencher com o entorno. Inicie o seu serviço de IA.',
    'Remover objetos neste computador',
    'Sem máscaras de IA, desfoque de lente ou remoção por IA na interface',
    'As remoções existentes continuam a aparecer',
    'Remoção avançada gratuita com o seu próprio serviço de IA',
  ],
  ru: [
    'Удалить',
    'Настроить',
    'Заполнить окружением',
    'Вкл.: быстро заполняется соседними пикселями. Выкл.: ИИ-сервис заполняет по вашему описанию.',
    'Сбросить ретушь',
    'Доступно только заполнение окружением. Запустите ваш ИИ-сервис.',
    'Удаление объектов на этом компьютере',
    'Без ИИ-масок, размытия объектива и удаления с ИИ в интерфейсе',
    'Существующие удаления по-прежнему отображаются',
    'Бесплатное расширенное удаление с вашим ИИ-сервисом',
  ],
  'zh-CN': [
    '移除',
    '调整',
    '用周围内容填充',
    '开启：用周围像素快速填充。关闭：AI 服务按您的描述填充。',
    '重置修饰',
    '目前只能用周围内容填充。请启动您的 AI 服务。',
    '在本机移除物体',
    '界面中不提供 AI 蒙版、镜头模糊或 AI 移除',
    '已有的移除仍会显示',
    '使用自己的 AI 服务免费进行高级移除',
  ],
  'zh-TW': [
    '移除',
    '調整',
    '用周圍內容填滿',
    '開啟：用周圍像素快速填滿。關閉：AI 服務依您的描述填滿。',
    '重設修飾',
    '目前只能用周圍內容填滿。請啟動您的 AI 服務。',
    '在本機移除物件',
    '介面中不提供 AI 遮罩、鏡頭模糊或 AI 移除',
    '現有的移除仍會顯示',
    '使用自己的 AI 服務免費進行進階移除',
  ],
};

const SETTINGS = 'editor.ai.settings.';

export function applyRemoveWords(lng: string) {
  const words = WORDS[lng];
  if (!words) return;
  const [remove, adjust, fill, on, reset, waiting, onDevice, freeMasks, freeShown, connector] = words;
  const theirs: Record<string, string> = {
    [`${SETTINGS}inpaintSelectionButton`]: remove,
    [`${SETTINGS}generativeReplaceTitle`]: remove,
    [`${SETTINGS}useBasicInpaint`]: fill,
    [`${SETTINGS}basicInpaintTooltipEnabled`]: on,
    'editor.ai.resetInpaintingTooltip': reset,
    'editor.ai.connection.connectorDisconnectedDesc': waiting,
    'settings.processing.ai.cpu.feature3': onDevice,
    'settings.processing.ai.aiFree.feature1': freeMasks,
    'settings.processing.ai.aiFree.feature2': freeShown,
    'settings.processing.ai.connector.feature2': connector,
  };
  // Their name for a new patch has a form per plural rule; all of them read the same.
  for (const form of ['', '_one', '_few', '_many', '_other']) {
    theirs[`editor.ai.patches.aiEdit${form}`] = `${remove} {{count}}`;
  }
  for (const [key, text] of Object.entries(theirs)) i18n.addResource(lng, 'translation', key, text);
  i18n.addResource(lng, 'ag', 'maskRemove', remove);
  i18n.addResource(lng, 'ag', 'maskAdjust', adjust);
}

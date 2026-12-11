import type {
  CardMeta,
  CombatTrickCandidate,
  DeckCardEntry,
  DraftOverlayState,
  DraftPickCandidate,
  ManaColor,
  MatchOverlayState,
  ThreatItem,
} from "@/types/tracker";

function makeCard(
  overrides: Partial<CardMeta> &
    Pick<
      CardMeta,
      | "arenaId"
      | "nameEn"
      | "manaCost"
      | "cmc"
      | "colors"
      | "types"
      | "rarity"
      | "orderMythic"
      | "orderColor"
    >
): CardMeta {
  return {
    setCode: "ECL",
    nameZh: null,
    typeLineZh: null,
    enText: "",
    zhText: "",
    isDfc: false,
    backZhName: null,
    backZhText: null,
    localArtCropPath: null,
    localFrontImgPath: null,
    localBackImgPath: null,
    frontImgLang: "zh",
    ...overrides,
  };
}

export function mergeHydratedCard(base: CardMeta, fetched: CardMeta): CardMeta {
  // Seed-only DB rows without local `.mtga` have `types: []` and placeholder `rarity`/`order*`.
  const hasFullMetadata = fetched.types.length > 0;
  return {
    ...base,
    nameEn: fetched.nameEn || base.nameEn,
    nameZh: fetched.nameZh ?? base.nameZh,
    manaCost: hasFullMetadata ? fetched.manaCost || base.manaCost : base.manaCost,
    cmc: hasFullMetadata ? fetched.cmc : base.cmc,
    colors: hasFullMetadata && fetched.colors.length > 0 ? fetched.colors : base.colors,
    types: hasFullMetadata ? fetched.types : base.types,
    typeLineZh: fetched.typeLineZh ?? base.typeLineZh,
    rarity: hasFullMetadata ? fetched.rarity || base.rarity : base.rarity,
    orderMythic: hasFullMetadata ? fetched.orderMythic : base.orderMythic,
    orderColor: hasFullMetadata ? fetched.orderColor : base.orderColor,
    enText: fetched.enText || base.enText,
    zhText: fetched.zhText || base.zhText,
    isDfc: fetched.isDfc || base.isDfc,
    backZhName: fetched.backZhName ?? base.backZhName,
    backZhText: fetched.backZhText ?? base.backZhText,
    localArtCropPath: fetched.localArtCropPath,
    localFrontImgPath: fetched.localFrontImgPath,
    localBackImgPath: fetched.localBackImgPath,
    frontImgLang: fetched.frontImgLang,
    // #9：真实评分优先；mock 预填值只在没有真实数据时兜底（Phase 4 将拆到独立 rating store）。
    limitedRating: fetched.limitedRating ?? base.limitedRating,
  };
}

export const MOCK_CARDS: Record<string, CardMeta> = {
  brigid: makeCard({
    arenaId: 98322,
    nameEn: "Brigid, Clachan's Heart // Brigid, Doun's Mind",
    nameZh: "小村之心布莉姬 // 小镇之智布莉姬",
    manaCost: "{2}{W}",
    cmc: 3,
    colors: ["W"],
    types: ["creature"],
    typeLineZh: "传奇生物～洁英／战士",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 0,
    isDfc: true,
    enText:
      "Whenever this creature enters or transforms into Brigid, Clachan's Heart, create a 1/1 green and white Kithkin creature token.\nAt the beginning of your first main phase, you may pay {G}. If you do, transform Brigid, Clachan's Heart.",
    zhText:
      "每当此生物进场或转化为小村之心布莉姬时，派出一个1/1，绿白双色的洁英衍生生物。\n在你的第一个行动阶段开始时，你可以支付{G}。若你如此作，则转化布莉姬。",
    backZhName: "小镇之智布莉姬",
    backZhText:
      "{T}：加X点{G}或X点{W}，X为由你操控的其他生物数量。\n在你的第一个行动阶段开始时，你可以支付{W}。若你如此作，则转化布莉姬。",
    limitedRating: { gihWr: 0.634, iwd: 0.088, alsa: 1.5, grade: "A+" },
  }),
  eirdu: makeCard({
    arenaId: 98329,
    nameEn: "Eirdu, Carrier of Dawn // Isilu, Carrier of Twilight",
    nameZh: "晨光神使埃尔度 // 暮光神使伊希路",
    manaCost: "{3}{W}{W}",
    cmc: 5,
    colors: ["W"],
    types: ["creature"],
    typeLineZh: "传奇生物～元素／神",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 0,
    isDfc: true,
    enText:
      "Flying, lifelink\nCreature spells you cast have convoke.\nAt the beginning of your first main phase, you may pay {B}. If you do, transform Eirdu, Carrier of Dawn.",
    zhText:
      "飞行，系命\n你施放的生物咒语具有召集异能。\n在你的第一个行动阶段开始时，你可以支付{B}。若你如此作，则转化埃尔度。",
    backZhName: "暮光神使伊希路",
    backZhText:
      "飞行，系命\n由你操控且非衍生物的其他生物均具有留存异能。\n在你的第一个行动阶段开始时，你可以支付{W}。若你如此作，则转化伊希路。",
    limitedRating: { gihWr: 0.642, iwd: 0.095, alsa: 1.4, grade: "A+" },
  }),
  oko: makeCard({
    arenaId: 98378,
    nameEn: "Oko, Lorwyn Liege // Oko, Shadowmoor Scion",
    nameZh: "洛温王侯瓯柯 // 暗影荒原后裔瓯柯",
    manaCost: "{2}{U}",
    cmc: 3,
    colors: ["U"],
    types: ["planeswalker"],
    typeLineZh: "传奇鹏洛客～瓯柯",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 1,
    isDfc: true,
    enText:
      "At the beginning of your first main phase, you may pay {G}. If you do, transform Oko, Lorwyn Liege.\n+2: Up to one target creature gains all creature types.\n+1: Target creature gets -2/-0 until your next turn.",
    zhText:
      "在你的第一个行动阶段开始时，你可以支付{G}。若你如此作，则转化瓯柯。\n+2：至多一个目标生物获得所有生物类别。\n+1：目标生物得-2/-0直到你的下一个回合。",
    backZhName: "暗影荒原后裔瓯柯",
    backZhText:
      "在你的第一个行动阶段开始时，你可以支付{U}。若你如此作，则转化瓯柯。\n−1：磨三张牌。你可以将其中一张永久物牌置于你手上。\n−3：派出两个3/3绿色麋鹿衍生生物。\n−6：选择一种生物类别，由你操控的该类别生物得+3/+3且具警戒与辟邪。",
    limitedRating: { gihWr: 0.629, iwd: 0.081, alsa: 1.6, grade: "A" },
  }),
  sygg: makeCard({
    arenaId: 98394,
    nameEn: "Sygg, Wanderwine Wisdom // Sygg, Wanderbrine Shield",
    nameZh: "漫酿智慧席格 // 漫涩灵盾席格",
    manaCost: "{1}{U}",
    cmc: 2,
    colors: ["U"],
    types: ["creature"],
    typeLineZh: "传奇生物～人鱼／法术师",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 1,
    isDfc: true,
    enText:
      "Sygg, Wanderwine Wisdom can't be blocked.\nWhenever this creature enters or transforms into Sygg, Wanderwine Wisdom, target creature gains \"Whenever this creature deals combat damage to a player or planeswalker, draw a card\" until end of turn.\nAt the beginning of your first main phase, you may pay {W}. If you do, transform Sygg.",
    zhText:
      "席格不能被阻挡。\n每当此生物进场或转化为漫酿智慧席格时，目标生物获得「造成战斗伤害时抓一张牌」直到回合结束。\n在你的第一个行动阶段开始时，你可以支付{W}。若你如此作，则转化席格。",
    backZhName: "漫涩灵盾席格",
    backZhText:
      "席格不能被阻挡。\n每当此生物转化为漫涩灵盾席格时，目标由你操控的生物获得反五色保护异能直到你的下一个回合。\n在你的第一个行动阶段开始时，你可以支付{U}。若你如此作，则转化席格。",
    limitedRating: { gihWr: 0.614, iwd: 0.068, alsa: 2.0, grade: "A" },
  }),
  ashling: makeCard({
    arenaId: 98444,
    nameEn: "Ashling, Rekindled // Ashling, Rimebound",
    nameZh: "复炎灰儿 // 霜缚灰儿",
    manaCost: "{1}{R}",
    cmc: 2,
    colors: ["R"],
    types: ["creature"],
    typeLineZh: "传奇生物～元素／术士",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 3,
    isDfc: true,
    enText:
      "Whenever this creature enters or transforms into Ashling, Rekindled, you may discard a card. If you do, draw a card.\nAt the beginning of your first main phase, you may pay {U}. If you do, transform Ashling, Rekindled.",
    zhText:
      "每当此生物进场或转化为复炎灰儿时，你可以弃一张牌。若你如此作，则抓一张牌。\n在你的第一个行动阶段开始时，你可以支付{U}。若你如此作，则转化复炎灰儿。",
    backZhName: "霜缚灰儿",
    backZhText:
      "每当此生物转化为霜缚灰儿时与在你的第一个行动阶段开始时，加两点任意颜色的单色法术力（仅限施放MV≥4的咒语）。\n在你的第一个行动阶段开始时，你可以支付{R}。若你如此作，则转化灰儿。",
    limitedRating: { gihWr: 0.651, iwd: 0.104, alsa: 1.2, grade: "S" },
  }),
  wayfinder: makeCard({
    arenaId: 98316,
    nameEn: "Changeling Wayfinder",
    nameZh: "探路化形",
    manaCost: "{3}",
    cmc: 3,
    colors: ["C"],
    types: ["creature"],
    typeLineZh: "生物～变形兽",
    rarity: "common",
    orderMythic: 3,
    orderColor: 31,
    enText: "Changeling. When this creature enters, search your library for a basic land card, reveal it, put it into your hand, then shuffle.",
    zhText: "化形\n当此生物进场时，从你的牌库中搜寻一张基本地牌，展示之，置于你手上，然后洗牌。",
    limitedRating: { gihWr: 0.581, iwd: 0.042, alsa: 3.1, grade: "B+" },
  }),
  rooftopPercher: makeCard({
    arenaId: 98317,
    nameEn: "Rooftop Percher",
    nameZh: "屋顶飞鸟",
    manaCost: "{5}",
    cmc: 5,
    colors: ["C"],
    types: ["creature"],
    typeLineZh: "生物～变形兽",
    rarity: "common",
    orderMythic: 3,
    orderColor: 31,
    enText:
      "Changeling\nFlying\nWhen Rooftop Percher enters, exile up to two target cards from graveyards. You gain 3 life.",
    zhText:
      "化形\n飞行\n当此生物进场时，将至多两张目标牌从坟墓场放逐。你获得3点生命。",
    limitedRating: { gihWr: 0.542, iwd: 0.011, alsa: 6.4, grade: "C+" },
  }),
  adeptWatershaper: makeCard({
    arenaId: 98318,
    nameEn: "Adept Watershaper",
    nameZh: "塑水专家",
    manaCost: "{2}{W}",
    cmc: 3,
    colors: ["W"],
    types: ["creature"],
    typeLineZh: "生物～人鱼／僧侣",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 0,
    enText: "Other tapped creatures you control have indestructible.",
    zhText: "由你操控且已横置的其他生物具有不灭异能。",
    limitedRating: { gihWr: 0.598, iwd: 0.055, alsa: 2.4, grade: "A-" },
  }),
  ajani: makeCard({
    arenaId: 98319,
    nameEn: "Ajani, Outland Chaperone",
    nameZh: "外域照护阿耶尼",
    manaCost: "{1}{W}{W}",
    cmc: 3,
    colors: ["W"],
    types: ["planeswalker"],
    typeLineZh: "传奇鹏洛客～阿耶尼",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 0,
    enText:
      "+1: Create a 1/1 green and white Kithkin creature token.\n-2: Ajani, Outland Chaperone deals 4 damage to target tapped creature.\n-8: Look at the top X cards of your library, where X is your life total. Put any number of nonland permanent cards with mana value 3 or less onto the battlefield.",
    zhText:
      "+1：派出一个1/1，绿白双色的洁英衍生生物。\n−2：阿耶尼对目标已横置的生物造成4点伤害。\n−8：检视你牌库顶的X张牌（X为你的总生命），将其中任意数量法术力值≤3的非地永久物牌放进战场。",
    limitedRating: { gihWr: 0.622, iwd: 0.075, alsa: 1.7, grade: "A" },
  }),
  cribSwap: makeCard({
    arenaId: 98327,
    nameEn: "Crib Swap",
    nameZh: "暗中掉包",
    manaCost: "{2}{W}",
    cmc: 3,
    colors: ["W"],
    types: ["kindred", "instant"],
    typeLineZh: "亲缘瞬间～变形兽",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 0,
    enText: "Changeling. Exile target creature. Its controller creates a 1/1 colorless Shapeshifter creature token with changeling.",
    zhText: "化形\n放逐目标生物。其操控者派出一个1/1无色且具化形异能的变形兽衍生生物。",
    limitedRating: { gihWr: 0.591, iwd: 0.049, alsa: 2.9, grade: "B+" },
  }),
  keepOut: makeCard({
    arenaId: 98336,
    nameEn: "Keep Out",
    nameZh: "撵开",
    manaCost: "{1}{W}",
    cmc: 2,
    colors: ["W"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "common",
    orderMythic: 3,
    orderColor: 0,
    enText:
      "Choose one —\n• Keep Out deals 4 damage to target tapped creature.\n• Destroy target enchantment.",
    zhText:
      "选择一项～\n• 撵开对目标已横置的生物造成4点伤害。\n• 消灭目标结界。",
    limitedRating: { gihWr: 0.569, iwd: 0.028, alsa: 4.6, grade: "B" },
  }),
  riverguardReflexes: makeCard({
    arenaId: 98350,
    nameEn: "Riverguard's Reflexes",
    nameZh: "护河卫的反应",
    manaCost: "{1}{W}",
    cmc: 2,
    colors: ["W"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "common",
    orderMythic: 3,
    orderColor: 0,
    enText:
      "Target creature gets +2/+2 and gains first strike until end of turn. Untap it.",
    zhText: "直到回合结束，目标生物得+2/+2且获得先攻异能。将它重置。",
    limitedRating: { gihWr: 0.558, iwd: 0.021, alsa: 5.2, grade: "B-" },
  }),
  glenElendra: makeCard({
    arenaId: 98369,
    nameEn: "Glen Elendra's Answer",
    nameZh: "艾蓝卓幽谷的回应",
    manaCost: "{2}{U}{U}",
    cmc: 4,
    colors: ["U"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 1,
    enText:
      "This spell can't be countered.\nCounter all spells your opponents control and all abilities your opponents control. Create a 1/1 blue and black Faerie creature token with flying for each spell and ability countered this way.",
    zhText:
      "此咒语不能被反击。\n反击所有由对手操控的咒语和异能。每以此法反击一个咒语或异能，派出一个1/1蓝黑双色具飞行的仙灵衍生生物。",
    limitedRating: { gihWr: 0.618, iwd: 0.071, alsa: 1.8, grade: "A" },
  }),
  runAwayTogether: makeCard({
    arenaId: 98385,
    nameEn: "Run Away Together",
    nameZh: "携手奔逃",
    manaCost: "{1}{U}",
    cmc: 2,
    colors: ["U"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "common",
    orderMythic: 3,
    orderColor: 1,
    enText: "Choose two target creatures controlled by different players. Return those creatures to their owners' hands.",
    zhText: "选择两个由不同牌手操控的目标生物。将这些生物移回其拥有者手上。",
    limitedRating: { gihWr: 0.562, iwd: 0.025, alsa: 5.0, grade: "B-" },
  }),
  brazenBluff: makeCard({
    arenaId: 106717,
    nameEn: "Brazen Bluff",
    nameZh: "大胆诈唬",
    manaCost: "{R}{R}",
    cmc: 2,
    colors: ["R"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 3,
    enText:
      "Choose target noncreature spell an opponent controls. That player may exile it. If they don't, you may cast a noncreature spell from your hand without paying its mana cost.",
    zhText:
      "选择目标由对手操控的非生物咒语。该牌手可以将它放逐。如果其未如此作，你可以从你手上施放一个非生物咒语，且不需支付其法术力费用。",
    limitedRating: { gihWr: 0.556, iwd: 0.018, alsa: 5.1, grade: "B-" },
  }),
  spellSnare: makeCard({
    arenaId: 98389,
    nameEn: "Spell Snare",
    nameZh: "圈套咒语",
    manaCost: "{U}",
    cmc: 1,
    colors: ["U"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 1,
    enText: "Counter target spell with mana value 2.",
    zhText: "反击目标法术力值为2的咒语。",
    limitedRating: { gihWr: 0.566, iwd: 0.029, alsa: 4.5, grade: "B" },
  }),
  thirstForIdentity: makeCard({
    arenaId: 98398,
    nameEn: "Thirst for Identity",
    nameZh: "渴求身份",
    manaCost: "{2}{U}",
    cmc: 3,
    colors: ["U"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 1,
    enText: "Draw three cards. Then discard two cards unless you discard a creature card.",
    zhText: "抓三张牌。然后除非你弃一张生物牌，否则弃两张牌。",
    limitedRating: { gihWr: 0.579, iwd: 0.039, alsa: 3.6, grade: "B+" },
  }),
  deceit: makeCard({
    arenaId: 98534,
    nameEn: "Deceit",
    nameZh: "虚妄",
    manaCost: "{4}{U/B}{U/B}",
    cmc: 6,
    colors: ["U", "B"],
    types: ["creature"],
    typeLineZh: "生物～元素／化身",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 7,
    enText:
      "When Deceit enters, if {U}{U} was spent to cast it, return up to one other target nonland permanent to its owner's hand.\nWhen Deceit enters, if {B}{B} was spent to cast it, target opponent reveals their hand. You choose a nonland card from it. That player discards that card.\nEvoke {U/B}{U/B}",
    zhText:
      "当此生物进场时，若施放它时支付过{U}{U}，则将至多另一个目标非地永久物移回拥有者手上。\n若支付过{B}{B}，则检视对手手牌并使其弃掉一张非地牌。\n呼魂{U/B}{U/B}",
    limitedRating: { gihWr: 0.619, iwd: 0.072, alsa: 1.9, grade: "A" },
  }),
  deepchannelDuelist: makeCard({
    arenaId: 98535,
    nameEn: "Deepchannel Duelist",
    nameZh: "通渠斗客",
    manaCost: "{W}{U}",
    cmc: 2,
    colors: ["W", "U"],
    types: ["creature"],
    typeLineZh: "生物～人鱼／士兵",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 5,
    enText:
      "At the beginning of your end step, untap target Merfolk you control.\nOther Merfolk you control get +1/+1.",
    zhText: "在你的结束步骤开始时，重置目标由你操控的人鱼。\n由你操控的其他人鱼得+1/+1。",
    limitedRating: { gihWr: 0.587, iwd: 0.044, alsa: 3.3, grade: "B+" },
  }),
  deepwayNavigator: makeCard({
    arenaId: 98536,
    nameEn: "Deepway Navigator",
    nameZh: "通径导航师",
    manaCost: "{W}{U}",
    cmc: 2,
    colors: ["W", "U"],
    types: ["creature"],
    typeLineZh: "生物～人鱼／法术师",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 5,
    enText:
      "Flash\nWhen Deepway Navigator enters, untap each other Merfolk you control.\nAs long as you attacked with three or more Merfolk this turn, Merfolk you control get +1/+0.",
    zhText:
      "闪现\n当此生物进场时，重置每个由你操控的其他人鱼。\n只要你本回合以三个或更多人鱼攻击过，由你操控的人鱼便得+1/+0。",
    limitedRating: { gihWr: 0.608, iwd: 0.061, alsa: 2.2, grade: "A" },
  }),
  championOfClachan: makeCard({
    arenaId: 98325,
    nameEn: "Champion of the Clachan",
    nameZh: "小村冠勇",
    manaCost: "{3}{W}",
    cmc: 4,
    colors: ["W"],
    types: ["creature"],
    typeLineZh: "生物～洁英／骑士",
    rarity: "rare",
    orderMythic: 1,
    orderColor: 0,
    enText:
      "Flash\nAs an additional cost to cast this spell, behold a Kithkin and exile it.\nOther Kithkin you control get +1/+1.\nWhen Champion of the Clachan leaves the battlefield, return the exiled card to its owner's hand.",
    zhText:
      "闪现\n请援洁英并放逐之，以作为施放此咒语的额外费用。\n由你操控的其他洁英得+1/+1。\n当此生物离开战场时，将所放逐的牌移回其拥有者手上。",
    limitedRating: { gihWr: 0.602, iwd: 0.058, alsa: 2.3, grade: "A-" },
  }),
  burdenedStoneback: makeCard({
    arenaId: 98324,
    nameEn: "Burdened Stoneback",
    nameZh: "负重背石者",
    manaCost: "{1}{W}",
    cmc: 2,
    colors: ["W"],
    types: ["creature"],
    typeLineZh: "生物～巨人／战士",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 0,
    enText:
      "Burdened Stoneback enters with two -1/-1 counters on it.\n{1}{W}, Remove a counter from Burdened Stoneback: Target creature gains indestructible until end of turn. Activate only as a sorcery.",
    zhText:
      "此生物进场时上面有两个-1/-1指示物。\n{1}{W}，从此生物上移去一个指示物：目标生物获得不灭异能直到回合结束。只能于法术时机起动。",
    limitedRating: { gihWr: 0.567, iwd: 0.027, alsa: 4.3, grade: "B" },
  }),
  barkOfDoran: makeCard({
    arenaId: 98321,
    nameEn: "Bark of Doran",
    nameZh: "杜蓝韧皮",
    manaCost: "{1}{W}",
    cmc: 2,
    colors: ["W"],
    types: ["artifact"],
    typeLineZh: "神器～武具",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 0,
    enText:
      "Equipped creature gets +0/+1.\nAs long as equipped creature's toughness is greater than its power, it assigns combat damage equal to its toughness rather than its power.\nEquip {1}",
    zhText:
      "佩带此武具的生物得+0/+1。\n只要佩带此武具的生物之防御力比其力量大，它便依照其防御力来分配战斗伤害，而不是依照力量。\n佩带{1}",
    limitedRating: { gihWr: 0.553, iwd: 0.017, alsa: 5.4, grade: "B-" },
  }),
  appealToEirdu: makeCard({
    arenaId: 98320,
    nameEn: "Appeal to Eirdu",
    nameZh: "求诸埃尔度",
    manaCost: "{3}{W}",
    cmc: 4,
    colors: ["W"],
    types: ["instant"],
    typeLineZh: "瞬间",
    rarity: "common",
    orderMythic: 3,
    orderColor: 0,
    enText: "Convoke\nOne or two target creatures each get +2/+1 until end of turn.",
    zhText: "召集\n一个或两个目标生物各得+2/+1直到回合结束。",
    limitedRating: { gihWr: 0.561, iwd: 0.024, alsa: 4.8, grade: "B-" },
  }),
  auntieSentence: makeCard({
    arenaId: 98404,
    nameEn: "Auntie's Sentence",
    nameZh: "大婶发落",
    manaCost: "{1}{B}",
    cmc: 2,
    colors: ["B"],
    types: ["sorcery"],
    typeLineZh: "法术",
    rarity: "common",
    orderMythic: 3,
    orderColor: 2,
    enText:
      "Choose one —\n• Target opponent reveals their hand. You choose a nonland permanent card from it. That player discards that card.\n• Target creature gets -2/-2 until end of turn.",
    zhText:
      "选择一项～\n• 目标对手展示其手牌。你选择其中一张非地永久物牌。该牌手弃掉该牌。\n• 目标生物得-2/-2直到回合结束。",
    limitedRating: { gihWr: 0.531, iwd: 0.008, alsa: 6.9, grade: "C" },
  }),
  boldwyrAggressor: makeCard({
    arenaId: 98446,
    nameEn: "Boldwyr Aggressor",
    nameZh: "波维尔侵攻者",
    manaCost: "{3}{R}{R}",
    cmc: 5,
    colors: ["R"],
    types: ["creature"],
    typeLineZh: "生物～巨人／战士",
    rarity: "uncommon",
    orderMythic: 2,
    orderColor: 3,
    enText: "Double strike\nOther Giants you control have double strike.",
    zhText: "连击\n由你操控的其他巨人具有连击异能。",
    limitedRating: { gihWr: 0.547, iwd: 0.015, alsa: 5.9, grade: "C+" },
  }),
  auroraAwakener: makeCard({
    arenaId: 98486,
    nameEn: "Aurora Awakener",
    nameZh: "极光醒眠师",
    manaCost: "{6}{G}",
    cmc: 7,
    colors: ["G"],
    types: ["creature"],
    typeLineZh: "生物～巨人／德鲁伊",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 4,
    enText:
      "Trample\nVivid — When Aurora Awakener enters, reveal cards from the top of your library until you reveal X permanent cards, where X is the number of colors among permanents you control. Put any number of those permanent cards onto the battlefield, then put the rest on the bottom in a random order.",
    zhText:
      "践踏\n异彩～当此生物进场时，从你牌库顶开始展示牌，直到展示出X张永久物牌为止（X为由你操控之永久物中的颜色数量），将其中任意数量放进战场。",
    limitedRating: { gihWr: 0.592, iwd: 0.052, alsa: 2.6, grade: "B+" },
  }),
  bloomTender: makeCard({
    arenaId: 98487,
    nameEn: "Bloom Tender",
    nameZh: "莳花师",
    manaCost: "{1}{G}",
    cmc: 2,
    colors: ["G"],
    types: ["creature"],
    typeLineZh: "生物～妖精／德鲁伊",
    rarity: "mythic",
    orderMythic: 0,
    orderColor: 4,
    enText: "Vivid — {T}: For each color among permanents you control, add one mana of that color.",
    zhText: "异彩～{T}：由你操控的永久物中每包括一种颜色，便加一点该色的法术力。",
    limitedRating: { gihWr: 0.605, iwd: 0.060, alsa: 2.1, grade: "A-" },
  }),
  ganglyStompling: makeCard({
    arenaId: 98548,
    nameEn: "Gangly Stompling",
    nameZh: "瘦长跺地妖",
    manaCost: "{2}{R/G}",
    cmc: 3,
    colors: ["R", "G"],
    types: ["creature"],
    typeLineZh: "生物～变形兽",
    rarity: "common",
    orderMythic: 3,
    orderColor: 11,
    enText: "Changeling. Trample.",
    zhText: "化形，践踏。",
    limitedRating: { gihWr: 0.538, iwd: 0.011, alsa: 6.6, grade: "C+" },
  }),
  eclipsedRealms: makeCard({
    arenaId: 98585,
    nameEn: "Eclipsed Realms",
    nameZh: "交蚀境域",
    manaCost: "",
    cmc: 0,
    colors: [],
    types: ["land"],
    typeLineZh: "地",
    rarity: "uncommon",
    orderMythic: 4,
    orderColor: 31,
    enText:
      "As Eclipsed Realms enters, choose Elemental, Elf, Faerie, Giant, Goblin, Kithkin, Merfolk, or Treefolk.\n{T}: Add {C}.\n{T}: Add one mana of any color. Spend this mana only to cast a spell of the chosen type or activate an ability of a source of the chosen type.",
    zhText:
      "于此地进场时，选择元素，妖精，仙灵，巨人，鬼怪，洁英，人鱼或树妖。\n{T}：加{C}。\n{T}：加一点任意颜色的法术力（仅限所选类别之咒语或异能）。",
    limitedRating: { gihWr: 0.574, iwd: 0.032, alsa: 3.8, grade: "B" },
  }),
  evolvingWilds: makeCard({
    arenaId: 98586,
    nameEn: "Evolving Wilds",
    nameZh: "成形野地",
    manaCost: "",
    cmc: 0,
    colors: [],
    types: ["land"],
    typeLineZh: "地",
    rarity: "common",
    orderMythic: 4,
    orderColor: 31,
    enText: "{T}, Sacrifice Evolving Wilds: Search your library for a basic land card, put it onto the battlefield tapped, then shuffle.",
    zhText: "{T}，牺牲成形野地：从你的牌库中搜寻一张基本地牌，将之横置放进战场，然后洗牌。",
    limitedRating: { gihWr: 0.545, iwd: 0.013, alsa: 6.2, grade: "C+" },
  }),
};

export const MOCK_LIMITED_TRICKS_POOL: CombatTrickCandidate[] = [
  {
    card: MOCK_CARDS.brazenBluff,
    tags: ["软反击", "放逐咒语"],
    tagKeys: ["overlay.threatReasons.counter"],
  },
  {
    card: MOCK_CARDS.spellSnare,
    tags: ["1费反击", "反击2费"],
    tagKeys: ["overlay.threatReasons.counter"],
  },
  {
    card: MOCK_CARDS.keepOut,
    tags: ["瞬间去除", "获得生命"],
    tagKeys: ["overlay.threatReasons.removal"],
  },
  {
    card: MOCK_CARDS.riverguardReflexes,
    tags: ["战斗诡计", "不灭"],
    tagKeys: [
      "overlay.threatReasons.protection",
      "overlay.threatReasons.combatTrick",
    ],
  },
  {
    card: MOCK_CARDS.runAwayTogether,
    tags: ["瞬间回手", "双目标"],
    tagKeys: ["overlay.threatReasons.bounce"],
  },
  {
    card: MOCK_CARDS.cribSwap,
    tags: ["瞬间放逐", "变形"],
    tagKeys: ["overlay.threatReasons.removal"],
  },
  {
    card: MOCK_CARDS.thirstForIdentity,
    tags: ["瞬间抓牌", "滤牌"],
    tagKeys: ["overlay.threatReasons.cardDraw"],
  },
  {
    card: MOCK_CARDS.glenElendra,
    tags: ["反击", "派出仙灵"],
    tagKeys: ["overlay.threatReasons.counter"],
  },
];

// DevTools Mock 演示数据：仅用于预览 S/A 徽标与悬停信息布局，非实机威胁评分。
// reasons 必须与真实牌面一致（Issue #70：复炎灰儿曾被误标为“持续直伤引擎”）。
export const MOCK_BOMB_THREATS: ThreatItem[] = [
  {
    instanceId: 501,
    card: MOCK_CARDS.ashling,
    zone: "battlefield",
    tier: "S",
    threatScore: 95,
    ptText: "2/2",
    isTapped: false,
    isToken: false,
    count: 1,
    reasons: ["秘稀双面威胁", "进场/转化弃抓滤牌", "背面法术力加速（MV≥4）"],
  },
  {
    instanceId: 502,
    card: MOCK_CARDS.eirdu,
    zone: "battlefield",
    tier: "A",
    threatScore: 86,
    ptText: "5/5",
    isTapped: true,
    isToken: false,
    count: 2,
    reasons: ["高攻飞行系命", "生物召集提速"],
  },
];

export function filterTricksByOpenMana(
  pool: CombatTrickCandidate[],
  totalOpenMana: number,
  availableColors: Record<ManaColor, number>
): CombatTrickCandidate[] {
  if (totalOpenMana <= 0) {
    return [];
  }
  const colorSet = new Set<ManaColor>(
    (["W", "U", "B", "R", "G", "C"] as ManaColor[]).filter(
      (c) => (availableColors[c] ?? 0) > 0
    )
  );
  return pool
    .filter((item) => {
      if (item.card.cmc > totalOpenMana) {
        return false;
      }
      if (colorSet.size === 0) {
        return true;
      }
      const reqColors = item.card.colors.filter((c) => c !== "C");
      return reqColors.length === 0 || reqColors.every((c) => colorSet.has(c));
    })
    .slice(0, 5);
}

export function createMockMatchState(): MatchOverlayState {
  const playerDeck: DeckCardEntry[] = [
    { card: MOCK_CARDS.brigid, initialCount: 1, remainingCount: 1, drawProbability: 0.063 },
    { card: MOCK_CARDS.sygg, initialCount: 1, remainingCount: 1, drawProbability: 0.063, justChanged: "drawn" },
    { card: MOCK_CARDS.deepwayNavigator, initialCount: 1, remainingCount: 1, drawProbability: 0.063 },
    { card: MOCK_CARDS.deepchannelDuelist, initialCount: 2, remainingCount: 2, drawProbability: 0.125 },
    { card: MOCK_CARDS.wayfinder, initialCount: 2, remainingCount: 2, drawProbability: 0.125 },
    { card: MOCK_CARDS.spellSnare, initialCount: 2, remainingCount: 1, drawProbability: 0.063 },
    { card: MOCK_CARDS.keepOut, initialCount: 2, remainingCount: 1, drawProbability: 0.063 },
    { card: MOCK_CARDS.runAwayTogether, initialCount: 1, remainingCount: 0, drawProbability: 0 },
    { card: MOCK_CARDS.eclipsedRealms, initialCount: 4, remainingCount: 3, drawProbability: 0.188 },
    { card: MOCK_CARDS.evolvingWilds, initialCount: 5, remainingCount: 4, drawProbability: 0.25 },
  ];

  const openManaColors: Record<ManaColor, number> = {
    W: 1,
    U: 2,
    B: 0,
    R: 2,
    G: 0,
    C: 0,
  };

  return {
    inMatch: true,
    matchId: "mock-match-ecl-001",
    formatCategory: "limited",
    formatLabel: "ECL Premier Draft · BO1",
    setCode: "ECL",
    turnNumber: 5,
    onPlay: true,
    playerLibraryCount: 16,
    playerLandsRemaining: 7,
    playerDeck,
    opponentPlayed: [
      { card: MOCK_CARDS.ashling, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.eirdu, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.keepOut, initialCount: 2, remainingCount: 2, drawProbability: 0 },
      { card: MOCK_CARDS.spellSnare, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.eclipsedRealms, initialCount: 3, remainingCount: 3, drawProbability: 0 },
    ],
    playerGraveyard: [],
    playerExile: [],
    opponentGraveyard: [],
    opponentExile: [],
    opponentHandSlots: [
      { instanceId: 301, drawnTurn: 1, isOpeningHand: true, zone: "hand" },
      {
        instanceId: 302,
        drawnTurn: 1,
        isOpeningHand: true,
        zone: "hand",
        revealedCard: MOCK_CARDS.spellSnare,
      },
      { instanceId: 303, drawnTurn: 3, isOpeningHand: false, zone: "hand" },
      {
        instanceId: 304,
        drawnTurn: 5,
        isOpeningHand: false,
        zone: "exile_playable",
        revealedCard: MOCK_CARDS.oko,
      },
    ],
    opponentThreats: MOCK_BOMB_THREATS,
    opponentOpenMana: {
      isAutoMode: true,
      totalOpenMana: 5,
      availableColors: openManaColors,
    },
    limitedTricks: filterTricksByOpenMana(MOCK_LIMITED_TRICKS_POOL, 5, openManaColors),
    recentBombAlert: MOCK_BOMB_THREATS[0],
  };
}

export function sortPackCardsMtgaOrder(cards: DraftPickCandidate[]): DraftPickCandidate[] {
  const byScoreDesc = [...cards].sort((a, b) => b.score - a.score);
  // #10：按对象引用而非 arenaId 折叠，同名牌重复时 rank 仍唯一。
  const rankByRef = new Map<DraftPickCandidate, number>();
  byScoreDesc.forEach((item, idx) => {
    rankByRef.set(item, idx + 1);
  });

  // Real MTGA `.mtga` `Order_MythicToCommon` is ascending (`0=Mythic, 1=Rare, 2=Uncommon, 3=Common, 4=Land`).
  return [...cards]
    .sort((a, b) => {
      if (a.card.orderMythic !== b.card.orderMythic) {
        return a.card.orderMythic - b.card.orderMythic;
      }
      if (a.card.orderColor !== b.card.orderColor) {
        return a.card.orderColor - b.card.orderColor;
      }
      return a.card.arenaId - b.card.arenaId;
    })
    .map((item, idx) => ({
      ...item,
      gridIndex: idx,
      rank: rankByRef.get(item) ?? idx + 1,
    }));
}

export function createMockDraftState(): DraftOverlayState {
  const rawPack: DraftPickCandidate[] = [
    {
      card: MOCK_CARDS.brigid,
      gridIndex: 0,
      rank: 1,
      score: 94.2,
      synergyDelta: 6.4,
      source: "cloud",
      reasons: ["白蓝强协同双面炸弹", "17Lands GIH WR 63.4% (A+)"],
    },
    {
      card: MOCK_CARDS.sygg,
      gridIndex: 1,
      rank: 2,
      score: 88.7,
      synergyDelta: 8.2,
      source: "cloud",
      reasons: ["契合当前白蓝已抓色组", "2费曲线保护人鱼"],
    },
    {
      card: MOCK_CARDS.wayfinder,
      gridIndex: 2,
      rank: 3,
      score: 84.5,
      synergyDelta: 5.1,
      source: "cloud",
      reasons: ["化形无色找地润滑", "所有部族协同均可触发"],
    },
    {
      card: MOCK_CARDS.eirdu,
      gridIndex: 3,
      rank: 4,
      score: 81.9,
      synergyDelta: 3.4,
      source: "cloud",
      reasons: ["纯白双面秘稀炸弹", "赋予手牌召集"],
    },
    {
      card: MOCK_CARDS.oko,
      gridIndex: 4,
      rank: 5,
      score: 79.6,
      synergyDelta: 2.8,
      source: "cloud",
      reasons: ["强力3费双面鹏洛客", "持续造食品与转化干扰"],
    },
    {
      card: MOCK_CARDS.deepwayNavigator,
      gridIndex: 5,
      rank: 6,
      score: 77.2,
      synergyDelta: 4.9,
      source: "cloud",
      reasons: ["白蓝人鱼主题核心引擎", "稳定补充手牌"],
    },
    {
      card: MOCK_CARDS.glenElendra,
      gridIndex: 6,
      rank: 7,
      score: 74.5,
      synergyDelta: 1.9,
      source: "local",
      reasons: ["高质量反击带飞兵返场"],
    },
    {
      card: MOCK_CARDS.ashling,
      gridIndex: 7,
      rank: 8,
      score: 73.1,
      synergyDelta: -2.5,
      source: "local",
      reasons: ["高强度双面炸弹，但需混红"],
    },
    {
      card: MOCK_CARDS.deceit,
      gridIndex: 8,
      rank: 9,
      score: 71.0,
      synergyDelta: -1.8,
      source: "local",
      reasons: ["蓝色可用单卡，双黑费用较吃法术力"],
    },
    {
      card: MOCK_CARDS.deepchannelDuelist,
      gridIndex: 9,
      rank: 10,
      score: 69.8,
      synergyDelta: 4.5,
      source: "local",
      reasons: ["白蓝部族领主增益"],
    },
    {
      card: MOCK_CARDS.cribSwap,
      gridIndex: 10,
      rank: 11,
      score: 67.4,
      synergyDelta: 2.1,
      source: "local",
      reasons: ["白色瞬间硬去除，带化形词条"],
    },
    {
      card: MOCK_CARDS.spellSnare,
      gridIndex: 11,
      rank: 12,
      score: 63.2,
      synergyDelta: 1.0,
      source: "local",
      reasons: ["低费互动针对2费核心曲线"],
    },
    {
      card: MOCK_CARDS.keepOut,
      gridIndex: 12,
      rank: 13,
      score: 59.8,
      synergyDelta: 0.8,
      source: "local",
      reasons: ["白色常规瞬间解"],
    },
    {
      card: MOCK_CARDS.runAwayTogether,
      gridIndex: 13,
      rank: 14,
      score: 56.1,
      synergyDelta: 0.4,
      source: "local",
      reasons: ["蓝色节奏回手配合进场异能"],
    },
    {
      card: MOCK_CARDS.rooftopPercher,
      gridIndex: 14,
      rank: 15,
      score: 51.3,
      synergyDelta: -0.5,
      source: "local",
      reasons: ["高费化形曲线填补"],
    },
  ];

  const sortedPack = sortPackCardsMtgaOrder(rawPack);

  return {
    inDraft: true,
    draftId: "mock-draft-ecl-p1p6",
    setCode: "ECL",
    packNumber: 1,
    pickNumber: 6,
    packCandidates: sortedPack,
    pickedCards: [
      { card: MOCK_CARDS.deepwayNavigator, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.deepchannelDuelist, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.spellSnare, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.keepOut, initialCount: 1, remainingCount: 1, drawProbability: 0 },
      { card: MOCK_CARDS.runAwayTogether, initialCount: 1, remainingCount: 1, drawProbability: 0 },
    ],
    colorCounts: { W: 1, U: 4, B: 0, R: 0, G: 0, C: 0 },
  };
}

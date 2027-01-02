//! The words the sentence check looks for, in each language a resume can be written in.

pub struct Words {
    /// A sentence that starts or ends with one says little of what was done.
    pub weak: &'static [&'static str],
    pub pronoun: &'static [&'static str],
    pub cliche: &'static [&'static str],
    pub filler: &'static [&'static str],
    /// Forms of `to be` that make a passive with the word after them. Empty: the language has no such check.
    pub passive: &'static [&'static str],
    pub participle: &'static [&'static str],
}

const EN: Words = Words {
    weak: &[
        "helped", "helping", "worked on", "worked with", "responsible for", "assisted", "assisted with", "participated in", "involved in", "was involved in", "handled",
        "tasked with", "supported", "contributed to", "in charge of", "duties included",
    ],
    pronoun: &["i", "i'm", "i've", "me", "my", "mine", "myself", "we", "our", "ours", "us"],
    cliche: &[
        "team player", "hard worker", "hard-working", "hardworking", "detail-oriented", "detail oriented", "go-getter", "self-starter", "think outside the box", "results-driven", "results-oriented",
        "passionate", "synergy", "go-to person", "dynamic", "track record", "best of breed", "fast-paced",
    ],
    filler: &["very", "really", "various", "several", "many", "quite", "basically", "actually", "successfully", "effectively", "etc", "a lot of"],
    passive: &["was", "were", "been", "being", "is", "are"],
    participle: &["ed", "made", "built", "given", "sent", "written", "done", "held", "taken", "shown", "chosen", "sold", "won", "led", "brought", "grown"],
};

const ES: Words = Words {
    weak: &[
        "ayudé", "ayudé a", "ayudar", "ayuda", "apoyo", "apoyé", "apoyo en", "colaboré", "colaboración en", "participé", "participación en", "responsable de", "encargado de", "encargada de", "trabajé en", "a cargo de",
        "me encargué de",
    ],
    pronoun: &["yo", "mi", "mis", "me", "mío", "mía", "nosotros", "nosotras", "nuestro", "nuestra", "nuestros", "nuestras"],
    cliche: &[
        "trabajo en equipo", "proactivo", "proactiva", "apasionado", "apasionada", "orientado a resultados", "orientada a resultados", "trabajador", "trabajadora", "dinámico", "dinámica", "multitarea", "sinergia",
        "buena presencia", "ganas de aprender", "perfeccionista", "atención al detalle",
    ],
    filler: &["muy", "varios", "varias", "diversos", "diversas", "muchos", "muchas", "bastante", "realmente", "exitosamente", "eficazmente", "etc"],
    passive: &["fue", "fueron", "ser", "sido", "era", "eran", "es", "son"],
    participle: &["ado", "ada", "ados", "adas", "ido", "ida", "idos", "idas", "hecho", "hecha", "hechos", "hechas", "escrito", "escrita"],
};

const FR: Words = Words {
    weak: &[
        "aidé", "aide à", "aide", "assisté", "assistance à", "participé à", "participation à", "contribué à", "contribution à", "responsable de", "chargé de", "chargée de", "travaillé sur", "en charge de", "soutien à",
        "implication dans",
    ],
    pronoun: &["je", "j'ai", "moi", "mon", "ma", "mes", "nous", "notre", "nos", "me"],
    cliche: &[
        "esprit d'équipe", "dynamique", "motivé", "motivée", "passionné", "passionnée", "rigoureux", "rigoureuse", "force de proposition", "orienté résultats", "orientée résultats", "polyvalent", "polyvalente", "synergie",
        "autonome", "perfectionniste", "sens du détail",
    ],
    filler: &["très", "vraiment", "divers", "diverses", "plusieurs", "beaucoup", "assez", "efficacement", "avec succès", "etc", "différents", "différentes"],
    passive: &["été", "fut", "furent", "est", "sont", "était", "étaient"],
    participle: &["é", "ée", "és", "ées", "fait", "faite", "écrit", "écrite", "mis", "mise", "conçu", "conçue", "produit", "produite"],
};

const PT: Words = Words {
    weak: &[
        "ajudei", "ajudei a", "ajuda", "apoio", "apoiei", "apoio a", "auxiliei", "auxílio", "participei", "participação em", "colaborei", "responsável por", "encarregado de", "encarregada de", "trabalhei em",
        "trabalhei com", "envolvido em",
    ],
    pronoun: &["eu", "meu", "minha", "meus", "minhas", "me", "mim", "nós", "nosso", "nossa", "nossos", "nossas"],
    cliche: &[
        "trabalho em equipe", "proativo", "proativa", "apaixonado", "apaixonada", "orientado a resultados", "orientada a resultados", "dinâmico", "dinâmica", "multitarefa", "sinergia", "fora da caixa", "vontade de aprender",
        "perfeccionista", "atenção aos detalhes", "esforçado", "esforçada",
    ],
    filler: &["muito", "muitos", "muitas", "vários", "várias", "diversos", "diversas", "bastante", "realmente", "com sucesso", "eficazmente", "etc"],
    passive: &["foi", "foram", "ser", "sido", "era", "eram", "é", "são"],
    participle: &["ado", "ada", "ados", "adas", "ido", "ida", "idos", "idas", "feito", "feita", "feitos", "feitas", "escrito", "escrita"],
};

const KO: Words = Words {
    weak: &[
        "담당", "담당함", "담당했음", "담당했습니다", "도움", "도움을 줌", "도와줌", "보조", "보조함", "지원함", "참여", "참여함", "참여했음", "수행함", "업무 수행", "맡음", "관여", "관여함",
    ],
    pronoun: &["저", "저는", "제가", "저의", "저를", "나", "나는", "내가", "나의", "우리", "우리는", "우리가", "저희", "저희는", "저희가"],
    cliche: &[
        "열정적", "열정을 가지고", "성실한", "성실하게", "책임감 있", "책임감을 가지고", "꼼꼼한", "팀 플레이어", "창의적인", "원활한 커뮤니케이션", "원활한 소통", "적극적인", "적극적으로", "도전적인", "주도적으로", "최선을 다", "긍정적인", "친화력",
    ],
    filler: &["매우", "다양한", "많은", "여러", "아주", "정말", "굉장히", "상당히", "각종", "성공적으로", "효과적으로", "등등", "전반적인"],
    passive: &[],
    participle: &[],
};

const JA: Words = Words {
    weak: &[
        "担当", "担当した", "担当しました", "を担当", "手伝い", "手伝った", "手伝いました", "補助", "補助した", "サポート", "サポートした", "参加", "参加した", "参加しました", "携わった", "携わりました", "関与", "従事",
    ],
    pronoun: &["私", "僕", "俺", "我々", "私達", "わたし", "自分は", "自分が", "弊社"],
    cliche: &[
        "情熱を持って", "情熱的", "コミュニケーション能力", "協調性", "責任感", "真面目", "積極的", "主体的に", "前向き", "努力家", "向上心", "チームワーク", "臨機応変", "何事にも", "チャレンジ精神", "粘り強く",
    ],
    filler: &["とても", "非常に", "様々な", "さまざまな", "多くの", "色々な", "いろいろな", "かなり", "大変", "各種", "効果的に", "など多数"],
    passive: &[],
    participle: &[],
};

const ZH: Words = Words {
    weak: &["负责", "协助", "参与", "帮助", "配合", "辅助", "支持", "从事", "跟进", "参加", "协同", "主要负责", "负责了", "参与了", "协助了", "等工作"],
    pronoun: &["我", "我们", "本人", "咱们", "自己", "俺"],
    cliche: &[
        "充满热情", "热情", "吃苦耐劳", "认真负责", "团队合作精神", "团队精神", "责任心强", "工作认真", "积极主动", "善于沟通", "抗压能力", "学习能力强", "踏实肯干", "勤奋", "乐观开朗", "执行力强",
    ],
    filler: &["非常", "各种", "多种", "很多", "许多", "十分", "极其", "大量", "成功地", "有效地", "等等", "一些"],
    passive: &[],
    participle: &[],
};

pub fn words(lang: &str) -> &'static Words {
    match lang {
        "ko" => &KO,
        "ja" => &JA,
        "zh-Hans" => &ZH,
        "es" => &ES,
        "fr" => &FR,
        "pt-BR" => &PT,
        _ => &EN,
    }
}

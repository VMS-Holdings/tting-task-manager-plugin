//! How people name the columns of their tables, in the seven languages. Compared without case, accents, spaces and signs.

/// Headers of a column with only the given name.
pub const GIVEN: &str = "first name|given name|firstname|forename|名|nombre de pila|prenom|primeiro nome";

/// `(kind, field, names)`. The first match wins, so the narrower kind of a name comes first.
pub const COLUMNS: &[(&str, &str, &str)] = &[
    ("contact", "email", "이메일|이메일 주소|메일|메일 주소|전자우편|email|e-mail|email address|mail|メール|メールアドレス|eメール|邮箱|电子邮件|电子邮箱|邮件|correo|correo electronico|courriel|adresse e-mail|adresse email|endereco de e-mail"),
    ("contact", "last", "성|성씨|last name|surname|family name|lastname|姓|名字|苗字|氏|apellido|apellidos|nom de famille|sobrenome|ultimo nome"),
    ("contact", "first", GIVEN),
    // Whole names go to `first` too, and are split when the row is read.
    ("contact", "first", "이름|성명|성함|고객명|고객 이름|담당자명|담당자 이름|연락처 이름|고객|name|full name|contact|contact name|customer name|person|氏名|お名前|名前|担当者名|顧客名|姓名|联系人|联系人姓名|客户姓名|nombre|nombre completo|contacto|nom|nom complet|nom du contact|nome|nome completo|contato"),
    ("contact", "job", "직함|직책|직급|직위|job title|title|position|role|job|役職|肩書き|肩書|职位|职务|头衔|cargo|puesto|fonction|poste|intitule du poste|funcao"),
    ("contact", "mobile", "휴대폰|휴대전화|핸드폰|휴대폰 번호|휴대전화 번호|핸드폰 번호|모바일|mobile|mobile phone|cell|cell phone|携帯|携帯電話|携帯番号|手机|手机号|手机号码|movil|celular|telefono movil|portable|telephone portable"),
    ("contact", "phone", "전화|전화번호|연락처|전화 번호|phone|phone number|telephone|tel|電話|電話番号|tel番号|电话|电话号码|联系电话|telefono|numero de telefono|telephone|numero de telephone|telefone|numero de telefone"),
    ("contact", "company_text", "회사|회사명|거래처|거래처명|소속|업체|업체명|기관명|company|company name|organization|organisation|account|account name|会社|会社名|取引先|取引先名|所属|公司|公司名称|单位|客户公司|empresa|nombre de la empresa|entreprise|societe|nom de l'entreprise|nome da empresa|companhia"),
    ("contact", "role", "구매 역할|buying role|購買の役割|采购角色|rol de compra|role d'achat|papel na compra"),
    ("contact", "website", "웹사이트|홈페이지|website|web site|url|ウェブサイト|网站|sitio web|site web|site"),
    ("contact", "lifecycle", "관계 단계|고객 단계|lifecycle|lifecycle stage|ライフサイクル|客户阶段|etapa del ciclo de vida|phase du cycle de vie|estagio do ciclo de vida"),
    ("contact", "status", "상태|고객 상태|status|lead status|ステータス|状態|状态|estado|statut|situacao"),
    ("contact", "city", "도시|시|지역|city|town|市|都市|市区町村|城市|ciudad|ville|cidade"),
    ("contact", "owner", "담당자|담당|영업 담당|담당 영업|owner|contact owner|sales rep|assigned to|担当|担当者|営業担当|负责人|销售负责人|propietario|responsable|proprietaire|responsavel|proprietario"),
    ("company", "name", "거래처|고객사|고객사명|업체 이름|거래처명|거래처 이름|회사|회사명|회사 이름|업체|업체명|기관명|상호|company|company name|organization|organisation|account|account name|会社|会社名|取引先|取引先名|社名|公司|公司名称|公司名|单位|客户公司|empresa|nombre de la empresa|entreprise|societe|nom de l'entreprise|raison sociale|nome da empresa|razao social|이름|name|名称|名前|nombre|nom|nome"),
    ("company", "domain", "도메인|회사 도메인|domain|company domain|company domain name|ドメイン|域名|dominio|domaine|nom de domaine"),
    ("company", "website", "웹사이트|홈페이지|website|web site|url|ウェブサイト|ホームページ|网站|官网|sitio web|site web|site"),
    ("company", "industry", "업종|산업|업태|분야|industry|sector|業種|業界|行业|industria|sector|secteur|secteur d'activite|setor|ramo"),
    ("company", "ctype", "거래처 종류|거래처 유형|구분|종류|type|company type|種類|取引先区分|类型|公司类型|tipo|tipo de empresa|type d'entreprise"),
    ("company", "employees", "직원 수|직원수|임직원 수|사원 수|인원|employees|number of employees|headcount|従業員数|社員数|员工数|员工人数|empleados|numero de empleados|effectif|nombre d'employes|funcionarios|numero de funcionarios"),
    ("company", "revenue", "연 매출|연매출|매출|매출액|revenue|annual revenue|年商|売上|売上高|年收入|营业额|ingresos|ingresos anuales|facturacion|chiffre d'affaires|chiffre d'affaires annuel|receita|receita anual|faturamento"),
    ("company", "phone", "전화|전화번호|대표 전화|대표번호|회사 전화|연락처|phone|phone number|telephone|company phone|電話|電話番号|代表電話|电话|电话号码|公司电话|telefono|telephone|telefone"),
    ("company", "city", "도시|지역|city|市|都市|市区町村|城市|ciudad|ville|cidade"),
    ("company", "country", "나라|국가|country|国|国名|国家|pais|pays"),
    ("company", "descr", "설명|소개|비고|메모|description|about|notes|説明|備考|概要|描述|说明|备注|descripcion|notas|remarques|descricao|observacoes"),
    ("company", "owner", "담당자|담당|영업 담당|owner|company owner|account owner|担当|担当者|営業担当|负责人|propietario|responsable|proprietaire|responsavel|proprietario"),
    ("company", "lifecycle", "관계 단계|lifecycle|lifecycle stage|ライフサイクル|客户阶段|etapa del ciclo de vida|phase du cycle de vie|estagio do ciclo de vida"),
    ("company", "status", "상태|status|ステータス|状態|状态|estado|statut|situacao"),
    ("deal", "name", "거래|거래명|거래 이름|건명|안건|계약명|프로젝트|프로젝트명|이름|제목|deal|deal name|opportunity|opportunity name|name|title|取引|取引名|案件|案件名|商談名|名称|交易|交易名称|商机|商机名称|项目名称|negocio|nombre del negocio|oportunidad|nombre|transaction|nom de la transaction|affaire|opportunite|nom|nome do negocio|oportunidade|nome"),
    ("deal", "stage", "단계|거래 단계|영업 단계|진행 단계|상태|진행 상태|stage|deal stage|pipeline stage|status|ステージ|取引ステージ|段階|フェーズ|ステータス|阶段|交易阶段|销售阶段|状态|etapa|etapa del negocio|fase|estado|etape|phase|statut|estagio|etapa do negocio|situacao"),
    ("deal", "amount", "금액|거래 금액|거래금액|계약 금액|계약금액|견적 금액|예상 매출|매출|amount|deal amount|value|deal value|price|金額|取引金額|契約金額|见积金额|金额|交易金额|合同金额|importe|monto|cantidad|valor|montant|valeur|prix|quantia"),
    ("deal", "prob", "확률|성사 확률|성공 확률|probability|deal probability|win probability|確度|確率|受注確度|概率|成交概率|赢单率|probabilidad|probabilite|probabilidade"),
    ("deal", "close", "마감일|마감 예정일|마감|예상 마감일|계약일|계약 예정일|close date|expected close date|closing date|close|クローズ日|完了予定日|受注予定日|契約予定日|成交日期|预计成交日期|关闭日期|fecha de cierre|cierre|fecha prevista de cierre|date de cloture|date de fermeture|cloture|data de fechamento|fechamento"),
    ("deal", "owner", "담당자|담당|영업 담당|owner|deal owner|sales rep|担当|担当者|営業担当|负责人|销售负责人|propietario|responsable|proprietaire|responsavel|proprietario"),
    ("deal", "dtype", "거래 종류|거래 유형|종류|유형|구분|type|deal type|種類|取引タイプ|类型|交易类型|tipo|tipo de negocio|type de transaction"),
    ("deal", "priority", "우선순위|중요도|priority|優先度|优先级|prioridad|priorite|prioridade"),
    ("deal", "next_step", "다음 단계|다음 할 일|후속 조치|next step|next steps|次のステップ|次のアクション|下一步|siguiente paso|proximo paso|prochaine etape|proximo passo"),
    ("deal", "descr", "설명|내용|비고|메모|description|notes|details|説明|備考|内容|描述|说明|备注|descripcion|notas|remarques|descricao|observacoes"),
    ("deal", "won_reason", "성사 이유|수주 이유|closed won reason|won reason|win reason|受注理由|赢单原因|motivo de ganancia|raison du gain|motivo do ganho"),
    ("deal", "lost_reason", "실패 이유|실주 이유|closed lost reason|lost reason|loss reason|失注理由|输单原因|motivo de perdida|raison de la perte|motivo da perda"),
];

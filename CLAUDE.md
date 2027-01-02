# CLAUDE.md

tting-os 와 tting-task-manager 의 플러그인 레포에서 일하는 AI 에이전트의 가이드다. 두 앱은 합치지 않는다. 플러그인은 tting-os 를 기준으로 만들고 확인하며, tting-task-manager 에서도 쓰게 할지는 만들기 전에 정한다(`new --apps`). 플러그인 체계의 설계 정본은 workspace `docs/main/tting-task-manager/20261213_design/04-plugins.md` 다(workspace 의 `main/tting-task-manager-plugin` 으로 체크아웃했다면 `../../docs/main/tting-task-manager-plugin/INDEX.md` 부터 읽는다).

- 플러그인을 기획하고 · 만들고 · 앱에 붙여 보고 · 평가하고 · 릴리스하고 · 고치는 순서와 지킬 규약은 [`HARNESS.md`](./HARNESS.md) 에 있다. `plugins/` 나 `kit/` 를 건드리는 일은 `plugin-harness` 스킬로 시작한다. 명령은 `npm run harness`.
- 모든 플러그인이 똑같이 해야 하는 코드(앱과 주고받기, 저장, 도구와 승인 카드, 문구)는 `kit/` 에만 둔다. 플러그인 안에서 고치지 않는다.
- 플러그인이 저장하는 것은 모두 그 플러그인의 MCP 도구로 읽고 바꿀 수 있어야 한다. 다른 플러그인에 내주는 것도 도구다. 요약은 tting-os 위젯으로 만들고, 개수는 저장하는 자료를 보고 정한다.
- 플러그인은 `plugins/<id>/` 하나에 하나. 출발용 예제 `plugins/hello`(Rust) 를 복사해 시작한다. 저장, 화면, AI 호출과 AI 가 답하지 않을 때, 도구와 승인 카드, 위젯, 되돌리기, 예시 데이터, 시험이 하나씩 들어 있다. 예제는 hello 하나만 둔다.
- 사람에게 보이는 글은 모두 `$t:<키>` 로 두고 `locales/` 에 7개 언어(en · ja · zh-Hans · ko · es · fr · pt-BR)를 모두 쓴다. 하나라도 빠지면 릴리스에서 빠진다.
- 플러그인을 기획하거나 고칠 때 `npm run connections` 로 플러그인끼리 내주는 호출을 보고 이을 것이 있는지 따진다. 규칙은 `CONTRIBUTING.md` 의 「Connecting plugins」 에만 둔다.
- 플러그인에 담긴 자료는 밖으로 내보내지 않는다. tting 클라우드로는 아무것도 보내지 않고, 사용자가 연결한 서비스로는 그 호스트를 `permissions.network` 에 적고 사용자가 시킨 것만 보낸다. XSS · SQL injection 을 포함한 보안 규칙은 `HARNESS.md` 의 「Security」 에만 둔다.
- 비밀값 · 키 파일 · `.env` 를 커밋하지 않는다. 플러그인 비밀은 `"type": "secret"` 설정으로 선언하거나, 화면에서 받은 키는 `host.set_secret` 으로 앱에 맡긴다. 읽는 것은 어느 쪽이든 `host.secret` 뿐이다.
- 스크립트는 Node 22 표준 라이브러리만 쓴다(의존성 없음). 고친 뒤 `npm test` · `npm run check` 를 통과시킨다.

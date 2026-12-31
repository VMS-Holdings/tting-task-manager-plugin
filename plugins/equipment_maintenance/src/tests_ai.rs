use crate::ai::{danger, days_before, since};
use crate::common::local;
use crate::others;
use chrono::Timelike;

#[test]
fn danger_is_told_without_the_model() {
    for t in [
        "모터에서 연기가 나요", "감전될 뻔했어요", "모터 쪽에 불이 났어요", "불이 붙었어요", "불길이 치솟아요", "탄내가 나고 찌릿했어요", "작업자가 다쳐서 멈췄어요", "손이 끼였어요", "가스 냄새가 나요", "There is smoke", "Someone got hurt", "The motor is on fire!", "It keeps sparking", "I smell gas",
        "ガス臭い", "火花が出ています", "煙が出ている", "手を挟まれた", "けがをしました", "有人受伤", "电机冒烟了", "有火花", "手被夹住了", "huele a humo", "hay fuego en el motor", "salen llamas", "il y a de la fumée", "le feu a pris dans l’armoire", "le moteur a pris feu", "tem fumaça", "o motor pegou fogo", "está em chamas", "ele se machucou",
    ] {
        assert!(danger(t), "{t}");
    }
}

#[test]
fn everyday_words_of_the_shop_are_no_danger() {
    for t in [
        "벨트에서 소리가 나요", "가스켓에서 기름이 새요", "조명 불이 나갔어요", "질소 가스 게이지가 낮아요", "용접 불꽃 가림막이 떨어졌어요", "점검을 내일로 연기해 주세요", "이물질이 끼였어요", "소화기 압력이 낮아요", "The belt is noisy", "The gauge reads 5", "Replace the gas gasket", "The fire extinguisher is out of date", "The fire door does not close", "It misfires",
        "ガスケットから油が漏れる", "ベルトの音だけがする", "点火プラグの交換", "灭火器过期了", "皮带有异响", "¿cómo te llamas?", "el extintor de incendio está vacío", "la junta de gas", "le voyant est au feu vert", "la porte coupe-feu ferme mal", "vou abrir um chamado", "o extintor de incêndio venceu",
    ] {
        assert!(!danger(t), "{t}");
    }
}

#[test]
fn words_for_a_time_become_a_time() {
    let now = others::at(plugin_kit::now_ms(), 0, 15, 30);
    let at = |t: &str| since(t, now).map(|ms| (days_before(now, ms), local(ms).hour(), local(ms).minute()));
    assert_eq!(at("어제 밤부터 멈췄어요"), Some((1, 21, 0)));
    assert_eq!(at("새벽 2시에 섰어요"), Some((0, 2, 0)));
    assert_eq!(at("3시쯤 멈췄어요"), Some((0, 15, 0)));
    assert_eq!(at("4시쯤 멈췄어요"), Some((0, 4, 0)));
    assert_eq!(at("오전 9시 20분에 멈춤"), Some((0, 9, 20)));
    assert_eq!(at("어제 오후 5시 반"), Some((1, 17, 30)));
    assert_eq!(at("오후 6시에 멈춤"), None);
    assert_eq!(at("멈췄어요"), None);
    let now = others::at(plugin_kit::now_ms(), 0, 20, 17);
    let at = |t: &str| since(t, now).map(|ms| (days_before(now, ms), local(ms).hour(), local(ms).minute()));
    assert_eq!(at("3시간 전부터 멈췄어요"), Some((0, 17, 17)));
    assert_eq!(at("20분 전에 멈췄어요"), Some((0, 19, 57)));
    assert_eq!(at("어제까지는 괜찮았는데 오늘 새벽 2시에 멈췄어요"), Some((0, 2, 0)));
    assert_eq!(at("오전에는 잘 됐는데 오후 1시에 멈췄어요"), Some((0, 13, 0)));
    assert_eq!(at("밤 12시에 멈췄어요"), Some((0, 0, 0)));
    assert_eq!(at("밤 1시에 멈췄어요"), Some((0, 1, 0)));
    assert_eq!(at("어젯밤 11시에 멈췄어요"), Some((1, 23, 0)));
    assert_eq!(at("월요일 오후 2시에 멈췄어요"), None);
    assert_eq!(at("28일 오후 2시에 멈췄어요"), None);
    assert_eq!(at("어제 고장 나더니 3시에 멈췄어요"), None);
}

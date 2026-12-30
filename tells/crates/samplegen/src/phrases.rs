//! Invented message text: Portuguese and English, accents, emoji, some Greek. Fictional.

use crate::world::{R, below, chance, pick};

const OWNER: &[&str] = &[
    "Bora correr amanhã de manhã? 🏃‍♀️",
    "Estou a caminho!",
    "Obrigada, a sério ❤️",
    "Já viste isto?",
    "haha não acredito 😂",
    "Vamos jantar sábado?",
    "Cheguei agora a casa",
    "Fico à tua espera no café",
    "Good luck today, you've got this!",
    "Can we move it to Thursday?",
    "Sounds perfect 👍",
    "Desculpa, só vi agora",
    "Que saudades!",
    "Amanhã ligo-te",
    "manda para ines.duarte@example.com se der",
    "Treino de corrida às 7h, vens?",
    "Está tudo bem contigo?",
    "Até já 😊",
];
const OWNER_2025: &[&str] = &[
    "Hoje fiz a minha primeira taça na roda de oleiro 🏺",
    "O forno da cerâmica estava cheio, vidrado só amanhã",
    "Aula de cerâmica outra vez, adoro",
];
const OTHER: &[&str] = &[
    "Claro! Que horas?",
    "Estou cansadíssima hoje",
    "Ahah sim 😄",
    "On my way",
    "Did you see the photos from Saturday?",
    "Perfeito, combinado",
    "Não posso hoje, desculpa 😕",
    "Ok!",
    "Tens tempo para um café esta semana?",
    "Haha true",
    "Γεια σου! Τα λέμε αύριο",
    "Søren says hi",
    "Zoë already booked the table",
    "That was so much fun 🎉",
    "Ligas-me depois?",
];

/// One message. Owner text drifts toward ceramics from 2025.
pub fn line(r: &mut R, owner: bool, year: i32) -> String {
    let base = if owner {
        if year >= 2025 && chance(r, 250) { *pick(r, OWNER_2025) } else { *pick(r, OWNER) }
    } else {
        *pick(r, OTHER)
    };
    // occasionally a second line (multi-line messages)
    if chance(r, 30) {
        let more = *pick(r, if owner { OWNER } else { OTHER });
        format!("{base}\n{more}")
    } else {
        base.to_owned()
    }
}

pub fn slug(r: &mut R) -> String {
    let words = ["trail-guide", "ceramics-101", "best-pastel-de-nata", "weekend-plans", "photo-walk", "recipe"];
    format!("{}-{}", pick(r, &words), below(r, 1000))
}

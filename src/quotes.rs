//! Quotes for the night scene, picked to suit the music's mood (from its
//! genre). Only well-attributed lines by public-domain authors; each has an
//! English and a Spanish version (the original plus a translation).

use crate::theme::FontMood;

pub struct Quote {
    pub en: &'static str,
    pub es: &'static str,
    pub author: &'static str,
}

const fn q(en: &'static str, es: &'static str, author: &'static str) -> Quote {
    Quote { en, es, author }
}

/// Ballads, acoustic, classical: tender and a little melancholy.
const CALM: &[Quote] = &[
    q("Music, when soft voices die,\nVibrates in the memory.", "La música, cuando las voces suaves mueren,\nvibra en la memoria.", "Percy Bysshe Shelley"),
    q("How sweet the moonlight sleeps upon this bank!", "¡Qué dulce duerme la luz de la luna sobre esta orilla!", "William Shakespeare"),
    q("The dark swallows will return\nto hang their nests on your balcony.", "Volverán las oscuras golondrinas\nen tu balcón sus nidos a colgar.", "Gustavo Adolfo Bécquer"),
    q("That it will never come again\nIs what makes life so sweet.", "Que nunca volverá a ocurrir\nes lo que hace la vida tan dulce.", "Emily Dickinson"),
    q("Forever is composed of nows.", "El siempre está hecho de ahoras.", "Emily Dickinson"),
    q("Hope is the thing with feathers\nThat perches in the soul.", "La esperanza es esa cosa con plumas\nque se posa en el alma.", "Emily Dickinson"),
    q("I have loved the stars too fondly\nto be fearful of the night.", "He amado las estrellas demasiado\npara temerle a la noche.", "Sarah Williams"),
];

/// R&B, lo-fi, indie, latin: night and dreams.
const CHILL: &[Quote] = &[
    q("It often seems to me that the night\nis still more richly coloured than the day.", "A menudo me parece que la noche\nestá aún más llena de color que el día.", "Vincent van Gogh"),
    q("She walks in beauty, like the night\nOf cloudless climes and starry skies.", "Ella camina bella, como la noche\nde climas despejados y cielos estrellados.", "Lord Byron"),
    q("The night has a thousand eyes,\nAnd the day but one.", "La noche tiene mil ojos,\ny el día solo uno.", "Francis William Bourdillon"),
    q("Let us go then, you and I,\nWhen the evening is spread out against the sky.", "Vamos entonces, tú y yo,\ncuando la tarde se extiende contra el cielo.", "T. S. Eliot"),
    q("Today is always still.", "Hoy es siempre todavía.", "Antonio Machado"),
    q("We are such stuff\nAs dreams are made on.", "Somos de la misma materia\nde la que están hechos los sueños.", "William Shakespeare"),
    q("All of life is a dream,\nand dreams are only dreams.", "Toda la vida es sueño,\ny los sueños, sueños son.", "Pedro Calderón de la Barca"),
];

/// Rock, metal, rap: fire and nerve.
const FIERCE: &[Quote] = &[
    q("Tyger Tyger, burning bright,\nIn the forests of the night.", "Tigre, tigre, que ardes brillante\nen los bosques de la noche.", "William Blake"),
    q("Energy is Eternal Delight.", "La energía es el eterno deleite.", "William Blake"),
    q("The road of excess leads\nto the palace of wisdom.", "El camino del exceso lleva\nal palacio de la sabiduría.", "William Blake"),
    q("The best way out is always through.", "La mejor salida siempre es atravesarlo.", "Robert Frost"),
    q("Do I dare\nDisturb the universe?", "¿Me atreveré\na perturbar el universo?", "T. S. Eliot"),
    q("One must still have chaos in oneself\nto give birth to a dancing star.", "Hay que llevar todavía un caos dentro\npara dar a luz una estrella danzante.", "Friedrich Nietzsche"),
];

/// Electronic, dance, reggaeton: joy and movement.
const BRIGHT: &[Quote] = &[
    q("Without music,\nlife would be a mistake.", "Sin música,\nla vida sería un error.", "Friedrich Nietzsche"),
    q("We should consider every day lost\non which we have not danced at least once.", "Deberíamos dar por perdido cada día\nen que no hayamos bailado al menos una vez.", "Friedrich Nietzsche"),
    q("I celebrate myself,\nand sing myself.", "Me celebro\ny me canto a mí mismo.", "Walt Whitman"),
    q("I am large,\nI contain multitudes.", "Soy inmenso,\ncontengo multitudes.", "Walt Whitman"),
    q("Youth, divine treasure,\nyou leave, never to return!", "Juventud, divino tesoro,\n¡ya te vas para no volver!", "Rubén Darío"),
    q("As long as I'm warm,\nlet the people laugh.", "Ande yo caliente,\nríase la gente.", "Luis de Góngora"),
];

/// Pop and everything else: music itself.
const MUSIC: &[Quote] = &[
    q("Music is the universal\nlanguage of mankind.", "La música es el lenguaje\nuniversal de la humanidad.", "Henry Wadsworth Longfellow"),
    q("Music expresses that which cannot be said\nand on which it is impossible to be silent.", "La música expresa lo que no puede decirse\ny sobre lo que es imposible callar.", "Victor Hugo"),
    q("If music be the food of love, play on.", "Si la música es el alimento del amor,\nque siga sonando.", "William Shakespeare"),
    q("Wanderer, there is no road;\nthe road is made by walking.", "Caminante, no hay camino,\nse hace camino al andar.", "Antonio Machado"),
    q("What is poetry? …\nPoetry… is you.", "¿Qué es poesía? …\nPoesía… eres tú.", "Gustavo Adolfo Bécquer"),
    q("To see a World in a Grain of Sand\nAnd a Heaven in a Wild Flower.", "Ver un mundo en un grano de arena\ny un cielo en una flor silvestre.", "William Blake"),
];

pub fn for_mood(mood: FontMood) -> &'static [Quote] {
    match mood {
        FontMood::Calm => CALM,
        FontMood::Chill => CHILL,
        FontMood::Aggressive => FIERCE,
        FontMood::Electric => BRIGHT,
        _ => MUSIC,
    }
}

/// The quote for this song at this moment: a new one every `every_s`
/// seconds, starting from one chosen by the song (`seed`).
pub fn pick(mood: FontMood, seed: u64, elapsed_s: f64, every_s: f64) -> (&'static Quote, usize) {
    let set = for_mood(mood);
    let step = (elapsed_s / every_s).max(0.0) as u64;
    let i = (seed.wrapping_add(step) % set.len() as u64) as usize;
    (&set[i], i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mood_has_quotes() {
        for m in [FontMood::Clean, FontMood::Calm, FontMood::Aggressive, FontMood::Chill, FontMood::Electric] {
            let set = for_mood(m);
            assert!(set.len() >= 5);
            assert!(set.iter().all(|q| !q.en.is_empty() && !q.es.is_empty() && !q.author.is_empty()));
        }
        let (a, _) = pick(FontMood::Calm, 3, 10.0, 60.0);
        let (b, _) = pick(FontMood::Calm, 3, 70.0, 60.0);
        assert!(!std::ptr::eq(a, b), "moves on after a while");
    }
}

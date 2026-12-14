//! Format list counters for the plain value and automatic appearance.
//! Use CSS Counter Styles Level 3 §§6–7 for the numbering algorithms.
//! XFA 3.3 ch. 27 uses a period even where CSS specifies another suffix.
use super::ListMarker;

impl ListMarker {
    pub(super) fn label(self, number: i64) -> String {
        let digits = |zero: char| {
            number
                .to_string()
                .chars()
                .map(|c| {
                    c.to_digit(10)
                        .and_then(|d| char::from_u32(zero as u32 + d))
                        .unwrap_or(c)
                })
                .collect::<String>()
        };
        let mut label = match self {
            Self::Disc => return "•".into(),
            Self::Circle => return "◦".into(),
            Self::Square => return "▪".into(),
            Self::None => return String::new(),
            Self::DecimalLeadingZero if number < 0 => format!("{number:03}"),
            Self::DecimalLeadingZero => format!("{number:02}"),
            Self::LowerLatin | Self::LowerAlpha => alphabetic(number, "abcdefghijklmnopqrstuvwxyz"),
            Self::UpperLatin | Self::UpperAlpha => alphabetic(number, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
            Self::LowerGreek => alphabetic(number, "αβγδεζηθικλμνξοπρστυφχψω"),
            Self::UpperGreek => alphabetic(number, "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ"),
            Self::Hangul => alphabetic(number, "가나다라마바사아자차카타파하"),
            Self::HangulConsonant => alphabetic(number, "ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ"),
            Self::Hiragana => alphabetic(number, "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよらりるれろわゐゑをん"),
            Self::HiraganaIroha => alphabetic(number, "いろはにほへとちりぬるをわかよたれそつねならむうゐのおくやまけふこえてあさきゆめみしゑひもせす"),
            Self::Katakana => alphabetic(number, "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワヰヱヲン"),
            Self::KatakanaIroha => alphabetic(number, "イロハニホヘトチリヌルヲワカヨタレソツネナラムウヰノオクヤマケフコエテアサキユメミシヱヒモセス"),
            Self::LowerRoman => additive(number, 3999, ROMAN).to_ascii_lowercase(),
            Self::UpperRoman => additive(number, 3999, ROMAN),
            Self::Hebrew => additive(number, 10999, HEBREW),
            Self::JapaneseFormal => cjk(number, Script::Japanese, true),
            Self::JapaneseInformal => cjk(number, Script::Japanese, false),
            Self::SimplifiedChineseFormal => cjk(number, Script::Simplified, true),
            Self::SimplifiedChineseInformal => cjk(number, Script::Simplified, false),
            Self::TraditionalChineseFormal => cjk(number, Script::Traditional, true),
            Self::TraditionalChineseInformal => cjk(number, Script::Traditional, false),
            Self::ArabicIndic => digits('٠'),
            Self::Persian | Self::Urdu => digits('۰'),
            Self::Khmer | Self::Cambodian => digits('០'),
            Self::Lao => digits('໐'),
            Self::Thai => digits('๐'),
            Self::Decimal => number.to_string(),
        };
        label.push('.');
        label
    }
}

fn alphabetic(mut number: i64, alphabet: &str) -> String {
    if number < 1 {
        return number.to_string();
    }
    let base = alphabet.chars().count() as i64;
    let mut result = String::new();
    while number > 0 {
        number -= 1;
        result.insert(0, alphabet.chars().nth((number % base) as usize).unwrap());
        number /= base;
    }
    result
}

const ROMAN: &[(i64, &str)] = &[
    (1000, "M"),
    (900, "CM"),
    (500, "D"),
    (400, "CD"),
    (100, "C"),
    (90, "XC"),
    (50, "L"),
    (40, "XL"),
    (10, "X"),
    (9, "IX"),
    (5, "V"),
    (4, "IV"),
    (1, "I"),
];

// The thousands include a geresh. Match 19 through 15 before 10 to
// preserve the traditional spellings of 15 and 16 in any position.
const HEBREW: &[(i64, &str)] = &[
    (10000, "י׳"),
    (9000, "ט׳"),
    (8000, "ח׳"),
    (7000, "ז׳"),
    (6000, "ו׳"),
    (5000, "ה׳"),
    (4000, "ד׳"),
    (3000, "ג׳"),
    (2000, "ב׳"),
    (1000, "א׳"),
    (400, "ת"),
    (300, "ש"),
    (200, "ר"),
    (100, "ק"),
    (90, "צ"),
    (80, "פ"),
    (70, "ע"),
    (60, "ס"),
    (50, "נ"),
    (40, "מ"),
    (30, "ל"),
    (20, "כ"),
    (19, "יט"),
    (18, "יח"),
    (17, "יז"),
    (16, "טז"),
    (15, "טו"),
    (10, "י"),
    (9, "ט"),
    (8, "ח"),
    (7, "ז"),
    (6, "ו"),
    (5, "ה"),
    (4, "ד"),
    (3, "ג"),
    (2, "ב"),
    (1, "א"),
];

fn additive(mut number: i64, max: i64, symbols: &[(i64, &str)]) -> String {
    if !(1..=max).contains(&number) {
        return number.to_string();
    }
    let mut result = String::new();
    for &(n, letters) in symbols {
        while number >= n {
            result.push_str(letters);
            number -= n;
        }
    }
    result
}

#[derive(Clone, Copy, Eq, PartialEq)]
enum Script {
    Japanese,
    Simplified,
    Traditional,
}

fn cjk(number: i64, script: Script, formal: bool) -> String {
    use Script::*;
    const DECIMAL: [char; 10] = ['〇', '一', '二', '三', '四', '五', '六', '七', '八', '九'];
    // Outside the longhand range CSS falls back to cjk-decimal,
    // which in turn falls back to decimal for negative values.
    if number < -9999 {
        return number.to_string();
    }
    if number > 9999 {
        return number
            .to_string()
            .bytes()
            .map(|b| DECIMAL[(b - b'0') as usize])
            .collect();
    }
    let (digits, units) = match (script, formal) {
        (Japanese, false) => ("〇一二三四五六七八九", "千百十"),
        (Japanese, true) => ("零壱弐参四伍六七八九", "阡百拾"),
        (Simplified | Traditional, false) => ("零一二三四五六七八九", "千百十"),
        (Simplified, true) => ("零壹贰叁肆伍陆柒捌玖", "仟佰拾"),
        (Traditional, true) => ("零壹貳參肆伍陸柒捌玖", "仟佰拾"),
    };
    if number == 0 {
        return digits.chars().next().unwrap().into();
    }
    let mut result = String::new();
    if number < 0 {
        result.push_str(match script {
            Japanese => "マイナス",
            Simplified => "负",
            Traditional => "負",
        });
    }
    let n = number.unsigned_abs() as usize;
    let mut zero = false;
    for (place, unit) in [1000, 100, 10, 1]
        .into_iter()
        .zip(units.chars().map(Some).chain([None]))
    {
        let digit = n / place % 10;
        if digit == 0 {
            // Japanese drops zeros. Chinese retains a single internal zero.
            zero = script != Japanese && n > place;
            continue;
        }
        if zero {
            result.push('零');
            zero = false;
        }
        // Informal Japanese omits one before a power of ten. Informal
        // Chinese does this only for the leading ten in 10 through 19.
        let omit_one = !formal && digit == 1 && place > 1 && (script == Japanese || n < 20);
        if !omit_one {
            result.push(digits.chars().nth(digit).unwrap());
        }
        if let Some(unit) = unit {
            result.push(unit);
        }
    }
    result
}

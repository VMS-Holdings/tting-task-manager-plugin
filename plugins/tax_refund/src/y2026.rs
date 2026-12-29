//! The rates and limits of Korean income tax for income earned in 2026. Rates are per thousand unless a name says otherwise.

pub const MAN: i64 = 10_000;

/// (up to, rate, taken off): the tax is `base x rate - taken off`.
pub const BRACKETS: [(i64, i64, i64); 8] = [
    (1_400 * MAN, 60, 0),
    (5_000 * MAN, 150, 126 * MAN),
    (8_800 * MAN, 240, 576 * MAN),
    (15_000 * MAN, 350, 1_544 * MAN),
    (30_000 * MAN, 380, 1_994 * MAN),
    (50_000 * MAN, 400, 2_594 * MAN),
    (100_000 * MAN, 420, 3_594 * MAN),
    (i64::MAX, 450, 6_594 * MAN),
];

/// (over, given at that point, rate of what is over).
pub const JOB_DEDUCTION: [(i64, i64, i64); 5] =
    [(0, 0, 700), (500 * MAN, 350 * MAN, 400), (1_500 * MAN, 750 * MAN, 150), (4_500 * MAN, 1_200 * MAN, 50), (10_000 * MAN, 1_475 * MAN, 20)];
pub const JOB_DEDUCTION_TOP: i64 = 2_000 * MAN;

pub const BASIC: i64 = 150 * MAN;
pub const SENIOR: i64 = 100 * MAN;
pub const DISABLED: i64 = 200 * MAN;
pub const SINGLE_PARENT: i64 = 100 * MAN;
pub const WOMAN: i64 = 50 * MAN;
pub const WOMAN_INCOME: i64 = 3_000 * MAN;
/// Born in this year or later: 20 or younger.
pub const YOUNG_FROM: i64 = 2006;
/// Born in this year or earlier: 60 or older.
pub const OLD_TO: i64 = 1966;
pub const SENIOR_TO: i64 = 1956;

pub const SIDE_SIMPLE_TO: i64 = 4_000 * MAN;
pub const SIDE_RATE_OVER: i64 = 497;
/// From this income of the year the simple rate is not allowed.
pub const SIDE_BIG: i64 = 7_500 * MAN;
pub const SIDE_HELD: i64 = 30;
/// Local income tax is this part of income tax.
pub const LOCAL: i64 = 100;

pub const HOUSING_SUB_TOP: i64 = 300 * MAN;
pub const HOUSING_SUB_SALARY: i64 = 7_000 * MAN;
pub const HOUSING_RATE: i64 = 400;
pub const HOUSING_TOP: i64 = 400 * MAN;
pub const WORKER_TOP: i64 = 2_500 * MAN;

pub const CARD_FLOOR: i64 = 250;
pub const CARD_CREDIT: i64 = 150;
pub const CARD_DEBIT: i64 = 300;
pub const CARD_LOCAL: i64 = 400;
pub const CARD_SALARY: i64 = 7_000 * MAN;
/// By the number of children, 2 and more alike: at or under `CARD_SALARY`, then over it.
pub const CARD_TOP: [[i64; 3]; 2] = [[300 * MAN, 350 * MAN, 400 * MAN], [250 * MAN, 275 * MAN, 300 * MAN]];
pub const CARD_EXTRA: [i64; 2] = [300 * MAN, 200 * MAN];

pub const SME_YOUTH: i64 = 900;
pub const SME_OTHER: i64 = 700;
pub const SME_TOP: i64 = 200 * MAN;
pub const SME_AGES: (i64, i64) = (1992, 2011);

pub const JOB_CREDIT_LOW: i64 = 130 * MAN;
pub const JOB_CREDIT_LOW_RATE: i64 = 550;
pub const JOB_CREDIT_BASE: i64 = 715_000;
pub const JOB_CREDIT_RATE: i64 = 300;
/// (salary over, limit at that point, taken off per thousand won over it, at least).
pub const JOB_CREDIT_TOP: [(i64, i64, i64, i64); 4] =
    [(0, 74 * MAN, 0, 74 * MAN), (3_300 * MAN, 74 * MAN, 8, 66 * MAN), (7_000 * MAN, 66 * MAN, 500, 50 * MAN), (12_000 * MAN, 50 * MAN, 500, 20 * MAN)];

/// Born in this year or earlier: a child of the child credit. Younger ones get child allowance instead.
pub const CHILD_TO: i64 = 2016;
pub const CHILD: [i64; 3] = [0, 25 * MAN, 55 * MAN];
pub const CHILD_MORE: i64 = 40 * MAN;
pub const BIRTH: [i64; 4] = [0, 30 * MAN, 50 * MAN, 70 * MAN];
pub const MARRIAGE: i64 = 50 * MAN;

pub const PENSION_SAVING_TOP: i64 = 600 * MAN;
pub const PENSION_TOP: i64 = 900 * MAN;
pub const PENSION_RATE: (i64, i64) = (150, 120);
/// The higher rates of pension savings and rent: salary up to the first, or income up to the second with 3.3% income.
pub const LOW_SALARY: i64 = 5_500 * MAN;
pub const LOW_INCOME: i64 = 4_500 * MAN;

pub const HOMETOWN_TOP: i64 = 2_000 * MAN;
pub const HOMETOWN_FULL: i64 = 10 * MAN;
pub const HOMETOWN_MID: i64 = 20 * MAN;
pub const HOMETOWN_MID_RATE: i64 = 400;
pub const HOMETOWN_RATE: i64 = 150;

pub const INSURANCE_TOP: i64 = 100 * MAN;
pub const INSURANCE_RATE: i64 = 120;
pub const INSURANCE_DISABLED_RATE: i64 = 150;

pub const MEDICAL_FLOOR: i64 = 30;
pub const MEDICAL_TOP: i64 = 700 * MAN;
pub const MEDICAL_RATE: i64 = 150;
pub const GLASSES_TOP: i64 = 50 * MAN;
pub const POSTPARTUM_TOP: i64 = 200 * MAN;
/// No limit on what is paid for those born in these years.
pub const MEDICAL_CHILD_FROM: i64 = 2019;
pub const MEDICAL_OLD_TO: i64 = 1961;

pub const TUITION_RATE: i64 = 150;
pub const TUITION_SCHOOL: i64 = 300 * MAN;
pub const TUITION_UNIV: i64 = 900 * MAN;
pub const UNIFORM_TOP: i64 = 50 * MAN;
pub const ACADEMY_FROM: i64 = 2018;

pub const RENT_TOP: i64 = 1_000 * MAN;
pub const RENT_RATE: (i64, i64) = (170, 150);
pub const RENT_SALARY: i64 = 8_000 * MAN;
pub const RENT_INCOME: i64 = 7_000 * MAN;

pub const RELIGIOUS_PART: i64 = 100;
pub const DONATION_PART: i64 = 300;
pub const DONATION_LOW: i64 = 1_000 * MAN;
pub const DONATION_RATE: (i64, i64) = (150, 300);

pub const STANDARD: i64 = 13 * MAN;
pub const STANDARD_NO_SALARY: i64 = 7 * MAN;

/// Premiums guessed from pay. Per 100,000.
pub const GUESS_PENSION: i64 = 4_750;
pub const GUESS_PENSION_TOP: i64 = 637 * MAN;
pub const GUESS_HEALTH: i64 = 3_595;
/// Of the health premium.
pub const GUESS_CARE: i64 = 13_140;
pub const GUESS_EMPLOYMENT: i64 = 900;

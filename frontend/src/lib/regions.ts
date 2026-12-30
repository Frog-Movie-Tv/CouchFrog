/**
 * The countries Where to watch can answer for: those TMDB lists services in
 * (its `/watch/providers/regions`, read on 2026-12-30). Named by the browser
 * (`codeName`), so only the codes are kept. A country missing here can still
 * be where someone is: Automatic takes any.
 */
export const REGIONS: string[] = (
	'AD AE AG AL AO AR AT AU AZ BA BB BE BF BG BH BM BO BR BS BY BZ CA CD CH CI CL CM CO CR CU ' +
	'CV CY CZ DE DK DO DZ EC EE EG ES FI FJ FR GB GF GG GH GI GP GQ GR GT GY HK HN HR HU ID IE ' +
	'IL IN IQ IS IT JM JO JP KE KR KW LB LC LI LT LU LV LY MA MC MD ME MG MK ML MT MU MW MX MY ' +
	'MZ NE NG NI NL NO NZ OM PA PE PF PG PH PK PL PS PT PY QA RO RS RU SA SC SE SG SI SK SM SN ' +
	'SV TC TD TH TN TR TT TW TZ UA UG US UY VA VE XK YE ZA ZM ZW'
).split(' ');

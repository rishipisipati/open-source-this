// Friendly aliases for generated schema types. Add one line per schema you use.
import type { components } from './schema';

type S = components['schemas'];
export type User = S['User'];
export type Problem = S['Problem'];
export type Bank = S['Bank'];
export type BankList = S['BankList'];
export type Item = S['Item'];
export type ItemPage = S['ItemPage'];
export type Recalibration = S['Recalibration'];
export type ImportRow = S['ImportRow'];
export type RowError = S['RowError'];
export type ImportValidation = S['ImportValidation'];
export type Presentation = S['Presentation'];
export type Ride = S['Ride'];
export type RideStarted = S['RideStarted'];
export type AnswerRequest = S['AnswerRequest'];
export type Outcome = S['Outcome'];
export type AnswerResult = S['AnswerResult'];
export type GateResult = S['GateResult'];
export type ThetaPoint = S['ThetaPoint'];
export type TopicStat = S['TopicStat'];
export type RideSummary = S['RideSummary'];
export type BankProgress = S['BankProgress'];
export type DifficultyLabel = S['DifficultyLabel'];

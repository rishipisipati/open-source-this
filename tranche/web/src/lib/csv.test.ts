import { describe, expect, it } from 'vitest';
import { escapeCsvCell, unescapeCsvCell, toCsv, parseCsv, parseImportCsv } from './csv';

describe('CSV formula-injection guard', () => {
  it('prefixes text cells starting with a formula trigger', () => {
    expect(escapeCsvCell('=HYPERLINK("http://x","y")')).toBe(`'=HYPERLINK("http://x","y")`);
    expect(escapeCsvCell('+1+2')).toBe("'+1+2");
    expect(escapeCsvCell('-2+3')).toBe("'-2+3");
    expect(escapeCsvCell('@SUM(A1)')).toBe("'@SUM(A1)");
    expect(escapeCsvCell('\tTab')).toBe("'\tTab");
    expect(escapeCsvCell('\rCR')).toBe("'\rCR");
    expect(escapeCsvCell('-')).toBe("'-");
    expect(escapeCsvCell('-13.31 pts')).toBe("'-13.31 pts");
  });

  it('leaves numbers and ordinary text untouched', () => {
    expect(escapeCsvCell(-1234)).toBe('-1234');
    expect(escapeCsvCell(0.5)).toBe('0.5');
    expect(escapeCsvCell('-13.31')).toBe('-13.31');
    expect(escapeCsvCell('+42')).toBe('+42');
    expect(escapeCsvCell('-1e6')).toBe('-1e6');
    expect(escapeCsvCell('Maya Okafor')).toBe('Maya Okafor');
    expect(escapeCsvCell("O'Brien")).toBe("O'Brien");
    expect(escapeCsvCell('2026-11-13')).toBe('2026-11-13');
    expect(escapeCsvCell('')).toBe('');
    expect(escapeCsvCell(null)).toBe('');
    expect(escapeCsvCell(undefined)).toBe('');
  });

  it('toCsv escapes before RFC 4180 quoting', () => {
    expect(toCsv([['name', 'shares'], ['=1+1', -5], ['a,b', '-0.25'], ['=A1,"x"', 1]])).toBe(
      `name,shares\r\n'=1+1,-5\r\n"a,b",-0.25\r\n"'=A1,""x""",1\r\n`,
    );
  });

  it('strips only a leading quote before a trigger on import', () => {
    expect(unescapeCsvCell("'=1+1")).toBe('=1+1');
    expect(unescapeCsvCell("'-2+3")).toBe('-2+3');
    expect(unescapeCsvCell("'@x")).toBe('@x');
    expect(unescapeCsvCell("'\tTab")).toBe('\tTab');
    expect(unescapeCsvCell("'hello")).toBe("'hello");
    expect(unescapeCsvCell("'")).toBe("'");
    expect(unescapeCsvCell("''=x")).toBe("''=x");
    expect(unescapeCsvCell('-13.31')).toBe('-13.31');
    expect(unescapeCsvCell("O'Brien")).toBe("O'Brien");
  });

  it('round-trips export → import', () => {
    const cells = ['=cmd|"/c calc"!A0', '+SUM(1)', '-x', '@me', '\tlead', "'quoted", 'plain', '-7.5', 'a,b\n"c"'];
    const csv = toCsv([cells]);
    expect(parseCsv(csv)[0]?.[0]).toBe(`'=cmd|"/c calc"!A0`);
    expect(parseImportCsv(csv)[0]).toEqual(cells);
  });
});

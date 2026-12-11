### Fixed

- **Proxy auto-config: `dateRange()` follows the rules** ([#2757](https://github.com/anefzaoui/misterdownloadmanager/pull/2757); thanks to [@Sinfinal](https://github.com/Sinfinal)): in a proxy auto-config (PAC) script, `dateRange(1, "JAN")` and other single dates were read as a range and matched most days of the year, a range with years that ended before it started matched today, and calls with nothing or nonsense in them matched too. Single dates now match only that date, ranges with years are read in order, and a call that makes no sense is false.

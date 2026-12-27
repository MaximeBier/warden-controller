-- `/skip` is a vote for everybody now. The buttons that skipped at once still do.
UPDATE settings SET value = rtrim(replace(replace(value || char(10),
        ' admin skip' || char(10), ' admin next' || char(10)),
        ' skip' || char(10), ' admin next' || char(10)), char(10))
    WHERE name = 'admin buttons';

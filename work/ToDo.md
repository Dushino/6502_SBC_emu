[ ] Konfigurace HW v souboru udaném jako parametr příkazové řádky:
    - Adresa od - do. Adresový rozsah periferie se v uvedeném rozsahu opakuje (neúplný adresový dekodér). Pokud se nevejde celočíselně, emulátor vydá chybu a ukončí se.
    - ID. Podporované jsou
        6520    PIA
        6522    VIA
        6526    CIA
        6530    RIOT
        6551    ACIA
        -       PORT_IN     ; obecný port se všemi bity vstupními
        -       PORT_OUT    ; obecný port se všemi bity výstupními
        -       MBANK       ; přepínač paměťové banky. Na daný rozsah paměti namapuje RAM. Emulátoér si sám spočítá potřebnou velikost paměti. 
        -       RAM         ; Adresový prosto pokrytý RAM. Může se překrývat se stránkovanou pamětí podle MBANK
        -       ROM         ; Oblast s ROM - zápis do této oblasti do ROM nezapíše do paměti nic
        -       VGA         ; Video adaptér - může se překrývat s ROM, pak reaguje pouze na zápis, čtení probíhá z ROM.

Obecná syntaxe:
        <ADR_FROM> - <ADR_TO> <ID> (<PARAMETRY>)
        
Pro CIA nebo ACIA je možno uvést zařízení počítače, kam se emulátor přímo připojí. Pokud není uvedeno, otevře se okno teminálu.
Pro paralelní porty se otevře okno, kde je každý bit graficky zobrazen jako 0 nebo 1 a klikem na něj se hodnota změní, pokud je to vstupní port.

Architektura VGA
- 40x30 znaků
- Offset $0000 - $04AF  Paměť znaků
         $04B0 - $07FF  Nevyužito
         $0800 - $0CAF  Paměť barvy popředí znaku v paletě BBGGGRRR
         $0CB0 - $0FFF  Nevyužito
         $1000 - $14AF  Paměť barvy pozadí znaku v paletě BBGGGRRR
         $14B0 - $17FF  Nevyužito
         $1800 - $1FFF  Znaková sada 256 znaků po 8 bytech
- Může se překrývat s ROM, pak při čtení.                   
- Inicializováno na: 0 pro pamět textu a barvy pozadí, $FF pro paměť textu.
- Parametr se souborem fontu je povinný.
- Zobrazí okno 

Např.
    $0000 - $B7FF RAM
    $B800 - $B80F ACIA  /dev/ttyUSB0
    $B810 - $B81F PIA
    $B820 - $B82F MBANK $0F $1000 - $1FFF   ; 16 bank paměti RAM mapované na adresy $1000 - $1FFF
    $C000 - $DFFF VGA ./font256.bin 3       ; 3 je násobek velikosti okna, tj. 1x1 pixel VGA periferie jsou 3x3 pixely na obrazovce hostitelského počítače.
    $C000 - $FFFF ROM ./my_rom.bin
    
- IRQ vodiče všech periferních obnovů se chovají, jako by byly propojeny hradlem AND ke vstupu IRQW procesoru.
- V systému může být více nezávislých periferií stejného typu, např. 2x ACIA.    

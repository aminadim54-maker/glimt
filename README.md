# Glimt

Ett eget skrivbord för Windows 11, skrivet i Rust. Glimt ersätter aktivitetsfältet med en docka, en ö och rutor av glas som följer dagens ljus.

![Glimt på bakgrunden Norrsken](visa/glimt.jpg)

## Det här finns

- **Dockan** med Start, sökning, dina appar, ljud och aviseringar. Den kan ligga nere i mitten, nere till vänster eller längs hela vänstra sidan. Den kan gömma sig, flytta sig för fönster eller alltid synas som en suddig list, och om du vill även i helskärm. Välj mellan 41 stilar, 3D-ikoner och hur ikonerna rör sig när du pekar. Stilarna är egna tolkningar av bilderna och namnen i [Windows 11 Taskbar Styler](https://windhawk.net/mods/windows-11-taskbar-styler), ingen kod därifrån används.
- **Ön** högst upp med klocka, musik och vad Claude eller Codex håller på med. När en ny låt börjar eller en notis kommer öppnar den sig en stund, även i spel och helskärm där allt annat försvinner. Peka på den för att styra musiken, klicka på låten för en större spelare och på en notis för att öppna den.
- **Hyllan i ön:** dra filer till ön så väntar de där, och dra dem vidare när du vill. Glimt minns bara var de ligger och flyttar eller kopierar dem aldrig själv.
- **Stor klocka** på skrivbordet i fyra stilar, och **åtta färdiga skrivbord** som byter bakgrund, färg, dockstil och klocka med ett klick. Du kan alltid gå tillbaka till ditt eget.
- **Om du vill:** musik i dockan med omslagets färg, datorns belastning i ön när något täcker skärmen, och fönster som delar på skärmen av sig själva.
- **Snabbval** för Bluetooth-enheter och Wi-Fi, en egen panel för ljudet och ikonerna för program i bakgrunden.
- **Rutor** för dator, kalender, fokus och anteckningar. Anteckningar öppnar och sparar vanliga txt-filer.
- **Sexton levande bakgrunder** som svarar på musen, bland annat en haj, ett svart hål, en neonstad, körsbärsblom vid Fuji, lava och flytande krom. Var och en har ett eget ljud som du kan slå på. Det hörs bara när skrivbordet är i fokus.
- **Fyra språk:** engelska, svenska, tyska och spanska. Engelska från början, byt i Settings → Look.
- **Eget tema, egna appikoner, egen låsskärm** och en lista där du kan ta bort appar du inte vill ha.
- **Lätt:** runt 25 MB RAM när den mättes på en dator med 16 GB.

| | |
|---|---|
| ![Hajen](visa/hajen.jpg) | ![Bakgrunder i inställningarna](visa/bakgrunder.jpg) |

## Kom igång

1. Ladda ner `Glimt.exe` från [Releases](../../releases/latest) och lägg den i en egen mapp.
2. Starta den. Filen är inte signerad, så Windows kan varna första gången. Vill du inte lita på den kan du bygga den själv, se nedan.
3. **Alt + mellanslag** öppnar Start. Högerklicka på dockan för inställningar.

Vill du sluta: Inställningar → Avinstallera → Ta bort Glimt. Då ställs det som Glimt har ändrat i Windows tillbaka.

## Bra att veta

- Glimt är ett hobbyprojekt och bara provat på en enda dator med Windows 11. Dockan och bakgrunden visas på huvudskärmen.
- Windows-tangenten öppnar Glimts Start, även ovanpå spel, men inte när ett program som körs som administratör är i fokus. För det lyssnar Glimt på tangentbordet, men bara för att se om Windows-tangenten trycks ensam. Inget sparas, och du kan stänga av det i Inställningar → Windows.
- Wi-Fi-lösenord som du skriver i panelen lämnas direkt till Windows och sparas inte av Glimt.
- Inloggningen är alltid Windows egen.
- Innan en app fästs i dockan kontrolleras dess signatur. Det ersätter inte ett antivirusprogram.
- Ljusspåret minns vilka program du använt under dagen. Det sparas bara på din dator, i mappen `.glimt` i din hemmapp. Där sparas också när och hur ofta appar har använts, för sorteringen i Start, som även läser Windows egna uppgifter om det. Är Ljusspåret pausat sparas inget av detta. Om du öppnar ljudkällan läser Glimt namnen på webbläsarens flikar för att hitta rätt. Notiser läses bara för att visas i ön och sparas inte. Från hyllan sparas bara filernas sökvägar. Glimt skickar ingenting vidare. Väljer du Sök på webben öppnas Google i din webbläsare.

## Bygg själv

Du behöver [Rust](https://rustup.rs) och Microsofts C++-byggverktyg.

```powershell
cargo build --release
cargo test
```

Programmet hamnar i `target\release\glimt.exe`. Testerna ritar också bilder av alla delar (`glimt-*.png`), så att du ser hur en ändring blev.

## Förslag och ändringar

Skriv en [issue](../../issues) om du har en idé eller hittat ett fel. Vill du ändra själv:

1. Gör en fork och en ny gren.
2. Ändra, och kör `cargo test`.
3. Öppna en pull request och berätta vad den gör. En bild hjälper om det syns.

När du skickar en pull request går du med på att din ändring delas under samma licens som resten.

## Licens

[PolyForm Noncommercial 1.0.0](LICENSE.md). Du får använda, ändra och dela Glimt privat och för annat som inte är kommersiellt. Du får inte sälja det eller använda det i ett företag.

---

**In English:** Glimt is a custom Windows 11 desktop in Rust: dock, island, glass widgets and live wallpapers. The interface is in English, Swedish, German or Spanish. Free for personal and other noncommercial use. Issues and pull requests are welcome in Swedish or English.

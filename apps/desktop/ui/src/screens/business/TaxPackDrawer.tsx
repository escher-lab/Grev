// Installing tax codes and rates from a pack Books comes with: the United States' sales tax by
// state, or German VAT. What the pack holds is listed with each one's rate today, and what the
// book has already is said; the accounts the tax is kept in are chosen, or made.

import { useQuery, useQueryClient } from "@tanstack/react-query";
import { type FormEvent, useId, useState } from "react";
import { keys, useEngine } from "../../app/context";
import { Icon } from "../../components/Icon";
import { readerLocale } from "../../format/amount";
import { formatDate } from "../../format/entry";
import { useT } from "../../i18n";
import { SelectField } from "./ContactDrawer";
import { AccountField, DrawerHead, ProblemNote, SideDrawer } from "./parts";
import { percentText } from "./TaxScreen";

const US_SALES = "Liabilities:Sales tax payable";
const SALES: Record<string, string> = {
  us: US_SALES,
  de: "Liabilities:VAT payable",
};
const PURCHASES = "Assets:Input VAT";

export function TaxPackDrawer(props: {
  isOpen: boolean;
  onClose: () => void;
  onDone: (text: string) => void;
}) {
  return (
    <SideDrawer isOpen={props.isOpen} onClose={props.onClose} wide>
      <PackForm {...props} />
    </SideDrawer>
  );
}

function PackForm(props: { onClose: () => void; onDone: (text: string) => void }) {
  const engine = useEngine();
  const queryClient = useQueryClient();
  const t = useT();
  const locale = readerLocale();
  const formId = useId();
  const packs = useQuery({ queryKey: keys.taxPacks, queryFn: () => engine.taxPacks() });
  const [packId, setPackId] = useState("us");
  const [chosen, setChosen] = useState<string[]>([]);
  const [sales, setSales] = useState(US_SALES);
  const [purchases, setPurchases] = useState(PURCHASES);
  const [perRate, setPerRate] = useState(false);
  const [problem, setProblem] = useState<unknown>(null);
  const [busy, setBusy] = useState(false);
  const pack = packs.data?.packs.find((one) => one.id === packId);
  const installable = (pack?.choices ?? []).filter((choice) => !choice.none && !choice.installed);

  async function install(event: FormEvent) {
    event.preventDefault();
    setProblem(null);
    setBusy(true);
    try {
      const outcome = await engine.dispatch({
        type: "installTaxPack",
        pack: packId,
        choices: chosen,
        salesAccount: sales,
        purchasesAccount: pack?.reclaimed ? purchases : "",
        accountPerRate: perRate,
      });
      await queryClient.invalidateQueries({ queryKey: keys.book });
      const result = outcome.result;
      props.onDone(
        result.type === "taxPackInstalled" && result.codes + result.rates > 0
          ? t("tax.installed", { codes: result.codes, rates: result.rates })
          : t("tax.installedNothing"),
      );
      props.onClose();
    } catch (error) {
      setProblem(error);
    } finally {
      setBusy(false);
    }
  }

  return (
    <>
      <DrawerHead title={t("taxPack.title")} onClose={props.onClose} />
      <form id={formId} className="body" onSubmit={install}>
        <SelectField
          label={t("taxPack.pack")}
          value={packId}
          onChange={(id) => {
            setPackId(id);
            setChosen([]);
            setSales(SALES[id] ?? US_SALES);
          }}
        >
          {(packs.data?.packs ?? []).map((one) => (
            <option key={one.id} value={one.id}>
              {one.name}
            </option>
          ))}
        </SelectField>
        {pack && (
          <>
            <p className="field-hint">
              {t("taxPack.checked", { date: formatDate(pack.checked, locale) })}
            </p>
            {packId === "us" && <p className="field-hint">{t("taxPack.local")}</p>}
            <fieldset className="tax-pack-choices">
              <legend>{t("taxPack.choices")}</legend>
              <div className="tax-pack-actions">
                <button
                  type="button"
                  className="btn btn-sm"
                  onClick={() => setChosen(installable.map((choice) => choice.code))}
                >
                  {t("taxPack.choices.all")}
                </button>
                <button type="button" className="btn btn-sm" onClick={() => setChosen([])}>
                  {t("taxPack.choices.none")}
                </button>
              </div>
              <ul className="tax-pack-list">
                {pack.choices.map((choice) => (
                  <li key={choice.code}>
                    <label className="check">
                      <input
                        type="checkbox"
                        disabled={choice.none || choice.installed}
                        checked={chosen.includes(choice.code)}
                        onChange={(event) =>
                          setChosen((current) =>
                            event.target.checked
                              ? [...current, choice.code]
                              : current.filter((code) => code !== choice.code),
                          )
                        }
                      />
                      <span className="tax-pack-choice">
                        <span>
                          {choice.name} <span className="muted">{choice.code}</span>
                        </span>
                        <span className="num">
                          {choice.rate !== null && percentText(t, choice.rate, locale)}
                        </span>
                      </span>
                    </label>
                    {choice.none && (
                      <span className="status">
                        <Icon name="none" size={18} />
                        {t("taxPack.noTax")}
                      </span>
                    )}
                    {choice.installed && (
                      <span className="status status-positive">
                        <Icon name="checkCircle" size={18} />
                        {t("taxPack.installed")}
                      </span>
                    )}
                  </li>
                ))}
              </ul>
            </fieldset>
            <AccountField
              label={t("taxPack.salesAccount")}
              value={sales}
              onChange={setSales}
              kinds={["liability"]}
              example={SALES[packId] ?? US_SALES}
            />
            {pack.reclaimed && (
              <AccountField
                label={t("taxPack.purchasesAccount")}
                value={purchases}
                onChange={setPurchases}
                kinds={["asset", "liability"]}
                example={PURCHASES}
              />
            )}
            <label className="check">
              <input
                type="checkbox"
                checked={perRate}
                onChange={(event) => setPerRate(event.target.checked)}
              />
              <span>{t("taxPack.perRate")}</span>
            </label>
          </>
        )}
        <ProblemNote problem={problem} />
      </form>
      <footer>
        <button
          type="submit"
          form={formId}
          className="btn btn-primary"
          disabled={busy || chosen.length === 0}
        >
          {t("taxPack.install")}
        </button>
        <button type="button" className="btn" onClick={props.onClose}>
          {t("business.cancel")}
        </button>
      </footer>
    </>
  );
}

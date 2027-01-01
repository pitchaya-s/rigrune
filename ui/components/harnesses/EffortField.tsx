import { useEffect, useState } from "react";
import type { Machine } from "../../lib/hosts";
import { SelectField } from "../FilterMenu";
import type { Installed } from "./HarnessForm";
import { effortName, modelsOf, type Model } from "./models";

/** How much the model of a harness thinks. Nothing means its default. */
export function EffortField({
  machine,
  harness: { name, usual, efforts = [], thinks, varies },
  model,
  value,
  onChange,
}: {
  machine: Machine;
  harness: Installed;
  /** The model that answers, if it isn't the default. */
  model: string;
  value: string;
  onChange: (effort: string) => void;
}) {
  const [models, setModels] = useState<Model[]>();
  useEffect(() => {
    if (!varies) return;
    let live = true;
    modelsOf(machine, name)
      .then((found) => live && setModels(found))
      // Then it shows what most models have.
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [machine, name, varies]);
  const own = models?.find(({ id }) => id === (model || usual))?.efforts;
  const choices = own ?? efforts;
  const gone = !!value && !!own && !own.includes(value);
  useEffect(() => {
    // The model that someone chose now doesn't have it.
    if (gone) onChange("");
  }, [gone]);
  return (
    <SelectField
      label={`Effort of ${name}`}
      value={gone ? "" : value}
      options={[
        {
          value: "",
          label: thinks
            ? `Default, ${effortName(thinks).toLowerCase()}`
            : "Default",
        },
        ...choices.map((effort) => ({
          value: effort,
          label: effortName(effort),
        })),
      ]}
      onChange={onChange}
    />
  );
}

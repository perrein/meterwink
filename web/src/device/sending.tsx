// Where the values go: Home Assistant, a database, a server, the memory card.

import { duration, inside, number, t } from '../base/i18n';
import { age } from '../base/store';
import { CardLine, CardProblem, saveTable } from '../parts/archive';
import { Glance, Lines, type PartProps } from '../parts/lines';
import { Button } from '../parts/ui';
import { InfluxLine, LINKS, MqttLine, WebhookLine } from './services';

export function SendingPart({ device, settings }: PartProps) {
  const { card, mqtt, influx, webhook } = device, sent = mqtt === 'connected' || influx.state === 'sent' || webhook.state === 'sent';
  return <>
    {card?.ready === false && <CardProblem size={card.size} />}
    <Glance facts={[
      [inside(LINKS[mqtt][0]), t`Home Assistant`],
      !sent || age.value === null ? ['–', t`nothing sent yet`] : [age.value < 5 ? t`now` : duration(age.value), t`since the last sending`],
      card?.ready ? [t`${number(card.free / 2 ** 30, 1)} GB`, t`free on the card`] : [card ? t`to format` : t`absent`, t`memory card`],
    ]}>
      {card?.ready && <><a class="button" href="#history">{t`See the photos`}</a><Button act={saveTable}>{t`Save the table`}</Button></>}
    </Glance>
    <Lines>
      <MqttLine settings={settings.mqtt} link={mqtt} />
      <InfluxLine settings={settings.influx} link={influx} />
      <WebhookLine settings={settings.webhook} link={webhook} />
      <CardLine settings={settings.archive} state={device} />
    </Lines>
  </>;
}

/** What the menu says of it. */
export const sendingState = ({ device: { card, demo }, settings: { mqtt, influx, webhook, archive } }: PartProps) => [
  mqtt.enabled && t`Home Assistant`, influx.enabled && 'InfluxDB', webhook.enabled && t`your server`, card?.ready && (archive.readings || archive.photos !== 'never') && t`card`,
].filter(Boolean).join(', ') || (demo ? t`Demonstration` : t`nowhere`);
export const sendingFails = ({ device: { mqtt, influx, webhook, archive, card } }: PartProps) =>
  mqtt === 'refused' || mqtt === 'unreachable' || influx.state === 'failed' || webhook.state === 'failed' || archive.state === 'failed' || card?.ready === false;

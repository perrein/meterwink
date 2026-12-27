//! The connection to the MQTT server. Its thread only hands over what happens; the application
//! decides in the main one.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use esp_idf_svc::mqtt::client::{
    Details, EspMqttClient, EspMqttEvent, EventPayload, LwtConfiguration, MqttClientConfiguration, QoS,
};
use esp_idf_svc::sys::{esp_crt_bundle_attach, esp_mqtt_error_type_t_MQTT_ERROR_TYPE_CONNECTION_REFUSED};
use log::{info, warn};
use meter_app::mqtt::{Connection, Event, Message};

use crate::http::{Certificates, certificates};

#[derive(Default)]
pub struct Mqtt(Option<(EspMqttClient<'static>, Receiver<Event>)>);

impl Mqtt {
    pub fn connect(&mut self, connection: Option<&Connection>) -> Result<(), String> {
        // Closes the one before, which has the same client name.
        self.0 = None;
        let Some(connection) = connection else { return Ok(()) };
        info!("connecting to {}", connection.url);
        let given = |text: &'_ str| (!text.is_empty()).then(|| text.to_owned());
        let (user, password) = (given(&connection.user), given(&connection.password));
        let Certificates { authority, own, key } = certificates(&connection.trust)?;
        let settings = MqttClientConfiguration {
            client_id: Some(&connection.client),
            username: user.as_deref(),
            password: password.as_deref(),
            keep_alive_interval: Some(Duration::from_secs(30)),
            reconnect_timeout: Some(Duration::from_secs(15)),
            crt_bundle_attach: authority.is_none().then_some(esp_crt_bundle_attach),
            server_certificate: authority,
            client_certificate: own,
            private_key: key,
            // The main thread waits this long at most when the server stops answering.
            network_timeout: Duration::from_secs(5),
            lwt: Some(LwtConfiguration {
                topic: &connection.will.topic,
                payload: connection.will.payload.as_bytes(),
                qos: QoS::AtLeastOnce,
                retain: connection.will.retain,
            }),
            ..Default::default()
        };
        let (sender, events) = channel();
        let client = EspMqttClient::new_cb(&connection.url, &settings, move |event| forward(&event, &sender))
            .map_err(|e| e.to_string())?;
        self.0 = Some((client, events));
        Ok(())
    }

    pub fn subscribe(&mut self, topics: &[String]) {
        let Some((client, _)) = &mut self.0 else { return };
        for topic in topics {
            if let Err(e) = client.subscribe(topic, QoS::AtLeastOnce) {
                warn!("mqtt: {topic}: {e}");
            }
        }
    }

    pub fn publish(&mut self, message: &Message) -> Result<(), String> {
        let (client, _) = self.0.as_mut().ok_or("no server")?;
        client
            .publish(&message.topic, QoS::AtLeastOnce, message.retain, message.payload.as_bytes())
            .map(drop)
            .map_err(|e| e.to_string())
    }

    pub fn event(&mut self) -> Option<Event> {
        self.0.as_ref()?.1.try_recv().ok()
    }
}

/// Called by the thread of the client.
fn forward(event: &EspMqttEvent, sender: &Sender<Event>) {
    let event = match event.payload() {
        EventPayload::Connected(_) => Event::Connected,
        EventPayload::Disconnected => Event::Disconnected,
        EventPayload::Error(e)
            if e.error_type() == esp_mqtt_error_type_t_MQTT_ERROR_TYPE_CONNECTION_REFUSED =>
        {
            Event::Refused
        }
        EventPayload::Error(_) => Event::Unreachable,
        // The commands are short: a message in several parts is not one.
        EventPayload::Received { topic: Some(topic), data, details: Details::Complete, .. } => {
            let payload = String::from_utf8_lossy(data).into_owned();
            Event::Received { topic: topic.into(), payload }
        }
        _ => return,
    };
    // Nobody listens any more when the client is being closed.
    let _ = sender.send(event);
}

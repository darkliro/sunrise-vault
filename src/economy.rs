use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::types::PlayerRef;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ResponseType {
    Success = 1,
    Failure = 2,
    NotImplemented = 3,
}

impl ResponseType {
    pub const fn id(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomyResponse {
    pub amount: f64,
    pub balance: f64,
    pub response_type: ResponseType,
    pub error_message: Option<String>,
}

impl EconomyResponse {
    pub fn success(amount: f64, balance: f64) -> Self {
        Self {
            amount,
            balance,
            response_type: ResponseType::Success,
            error_message: None,
        }
    }

    pub fn failure(amount: f64, balance: f64, error_message: impl Into<String>) -> Self {
        Self {
            amount,
            balance,
            response_type: ResponseType::Failure,
            error_message: Some(error_message.into()),
        }
    }

    pub fn not_implemented() -> Self {
        Self {
            amount: 0.0,
            balance: 0.0,
            response_type: ResponseType::NotImplemented,
            error_message: Some("Not implemented".to_string()),
        }
    }

    pub fn transaction_success(&self) -> bool {
        self.response_type == ResponseType::Success
    }

    pub fn into_result(self) -> Result<f64, String> {
        match self.response_type {
            ResponseType::Success => Ok(self.balance),
            ResponseType::Failure => Err(self
                .error_message
                .unwrap_or_else(|| "Transaction failed".to_string())),
            ResponseType::NotImplemented => Err(self
                .error_message
                .unwrap_or_else(|| "Not implemented".to_string())),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountBalance {
    pub world: Option<String>,
    pub player: Uuid,
    pub balance: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BankSnapshot {
    pub name: String,
    pub balance: f64,
    pub owner: Uuid,
    pub members: Vec<Uuid>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EconomySnapshot {
    #[serde(default)]
    pub accounts: Vec<AccountBalance>,
    #[serde(default)]
    pub banks: Vec<BankSnapshot>,
}

pub trait Economy: Send + Sync {
    fn is_enabled(&self) -> bool;
    fn name(&self) -> &str;
    fn has_bank_support(&self) -> bool {
        false
    }
    fn fractional_digits(&self) -> i32 {
        -1
    }
    fn format(&self, amount: f64) -> String;
    fn currency_name_plural(&self) -> &str {
        ""
    }
    fn currency_name_singular(&self) -> &str {
        ""
    }

    fn has_account(&self, player: &PlayerRef, world: Option<&str>) -> bool;
    fn create_player_account(&self, player: &PlayerRef, world: Option<&str>) -> bool;
    fn get_balance(&self, player: &PlayerRef, world: Option<&str>) -> f64;
    fn has(&self, player: &PlayerRef, world: Option<&str>, amount: f64) -> bool {
        self.get_balance(player, world) >= amount
    }
    fn withdraw_player(
        &self,
        player: &PlayerRef,
        world: Option<&str>,
        amount: f64,
    ) -> EconomyResponse;
    fn deposit_player(
        &self,
        player: &PlayerRef,
        world: Option<&str>,
        amount: f64,
    ) -> EconomyResponse;

    fn create_bank(&self, _name: &str, _player: &PlayerRef) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn delete_bank(&self, _name: &str) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn bank_balance(&self, _name: &str) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn bank_has(&self, _name: &str, _amount: f64) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn bank_withdraw(&self, _name: &str, _amount: f64) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn bank_deposit(&self, _name: &str, _amount: f64) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn is_bank_owner(&self, _name: &str, _player: &PlayerRef) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn is_bank_member(&self, _name: &str, _player: &PlayerRef) -> EconomyResponse {
        EconomyResponse::not_implemented()
    }
    fn get_banks(&self) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde::{Deserialize, Serialize};
    use uuid::Uuid;

    use super::{Economy, EconomyResponse, ResponseType};
    use crate::types::PlayerRef;

    struct DummyEconomy {
        balance: f64,
        nether_balance: f64,
    }

    impl Economy for DummyEconomy {
        fn is_enabled(&self) -> bool {
            true
        }

        fn name(&self) -> &str {
            "DummyEconomy"
        }

        fn format(&self, amount: f64) -> String {
            format!("${amount:.2}")
        }

        fn has_account(&self, _player: &PlayerRef, _world: Option<&str>) -> bool {
            true
        }

        fn create_player_account(&self, _player: &PlayerRef, _world: Option<&str>) -> bool {
            true
        }

        fn get_balance(&self, _player: &PlayerRef, world: Option<&str>) -> f64 {
            match world {
                Some("world_nether") => self.nether_balance,
                _ => self.balance,
            }
        }

        fn withdraw_player(
            &self,
            player: &PlayerRef,
            world: Option<&str>,
            amount: f64,
        ) -> EconomyResponse {
            let bal = self.get_balance(player, world);
            if amount > bal {
                EconomyResponse::failure(amount, bal, "Insufficient funds")
            } else {
                EconomyResponse::success(amount, bal - amount)
            }
        }

        fn deposit_player(
            &self,
            player: &PlayerRef,
            world: Option<&str>,
            amount: f64,
        ) -> EconomyResponse {
            let bal = self.get_balance(player, world);
            EconomyResponse::success(amount, bal + amount)
        }
    }

    fn assert_serde<T: Serialize + for<'de> Deserialize<'de>>() {}
    fn assert_send_sync<T: Send + Sync + ?Sized>() {}

    #[test]
    fn response_type_ids_match_vault_spec() {
        assert_eq!(ResponseType::Success.id(), 1);
        assert_eq!(ResponseType::Failure.id(), 2);
        assert_eq!(ResponseType::NotImplemented.id(), 3);
        assert_serde::<ResponseType>();
    }

    #[test]
    fn economy_response_constructors_and_into_result() {
        assert_serde::<EconomyResponse>();

        let ok = EconomyResponse::success(25.0, 125.0);
        assert!(ok.transaction_success());
        assert_eq!(ok.amount, 25.0);
        assert_eq!(ok.balance, 125.0);
        assert_eq!(ok.response_type, ResponseType::Success);
        assert_eq!(ok.error_message, None);
        assert_eq!(ok.into_result(), Ok(125.0));

        let err = EconomyResponse::failure(50.0, 10.0, "Insufficient funds");
        assert!(!err.transaction_success());
        assert_eq!(err.response_type, ResponseType::Failure);
        assert_eq!(err.error_message.as_deref(), Some("Insufficient funds"));
        assert_eq!(err.into_result(), Err("Insufficient funds".to_string()));

        let err_no_msg = EconomyResponse {
            amount: 1.0,
            balance: 0.0,
            response_type: ResponseType::Failure,
            error_message: None,
        };
        assert_eq!(
            err_no_msg.into_result(),
            Err("Transaction failed".to_string())
        );

        let ni = EconomyResponse::not_implemented();
        assert!(!ni.transaction_success());
        assert_eq!(ni.response_type, ResponseType::NotImplemented);
        assert_eq!(ni.into_result(), Err("Not implemented".to_string()));
    }

    #[test]
    fn economy_trait_object_safety_and_defaults() {
        assert_send_sync::<dyn Economy>();

        let eco: Arc<dyn Economy> = Arc::new(DummyEconomy {
            balance: 100.0,
            nether_balance: 25.0,
        });
        let player = PlayerRef::new(Uuid::nil(), "Steve");

        assert!(eco.is_enabled());
        assert_eq!(eco.name(), "DummyEconomy");
        assert!(!eco.has_bank_support());
        assert_eq!(eco.fractional_digits(), -1);
        assert_eq!(eco.format(12.5), "$12.50");
        assert_eq!(eco.currency_name_plural(), "");
        assert_eq!(eco.currency_name_singular(), "");

        assert!(eco.has(&player, None, 100.0));
        assert!(!eco.has(&player, None, 100.01));
        assert!(eco.has(&player, Some("world_nether"), 25.0));
        assert!(!eco.has(&player, Some("world_nether"), 30.0));

        assert_eq!(
            eco.withdraw_player(&player, None, 40.0).into_result(),
            Ok(60.0)
        );
        assert_eq!(
            eco.deposit_player(&player, Some("world_nether"), 10.0)
                .into_result(),
            Ok(35.0)
        );

        assert_eq!(
            eco.create_bank("guild", &player).response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.delete_bank("guild").response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.bank_balance("guild").response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.bank_has("guild", 10.0).response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.bank_withdraw("guild", 10.0).response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.bank_deposit("guild", 10.0).response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.is_bank_owner("guild", &player).response_type,
            ResponseType::NotImplemented
        );
        assert_eq!(
            eco.is_bank_member("guild", &player).response_type,
            ResponseType::NotImplemented
        );
        assert!(eco.get_banks().is_empty());
    }
}

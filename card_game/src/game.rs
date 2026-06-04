use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::action::RuleError;


#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Color {
    Red,
    Green,
    Blue,
    Yellow,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Card {
    Number { color: Color, value: u8 },
    Skip { color: Color },
    Reverse { color: Color },
    DrawTwo { color: Color },
    WildDrawFour,
    Wild,
}

impl Card {
    pub fn can_play_on(&self, top_card: &Card) -> bool {
        match (self, top_card) {
            (Card::Number { color: c1, value: v1 }, Card::Number { color: c2, value: v2 }) => c1 == c2 || v1 == v2,
            (Card::Skip { color: c1 }, Card::Skip { color: c2 }) => c1 == c2,
            (Card::Reverse { color: c1 }, Card::Reverse { color: c2 }) => c1 == c2,
            (Card::DrawTwo { color: c1 }, Card::DrawTwo { color: c2 }) => c1 == c2,
            (Card::WildDrawFour, _) => true,
            (Card::Wild, _) => true,
            _ => false,
        }
    }

    pub fn needs_color_choice(&self) -> bool {
        matches!(self, Card::Wild | Card::WildDrawFour)
    }


}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PlayerId(pub Uuid);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Player {
    pub id: PlayerId,
    pub num_cards: Vec<Card>

}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerPublicState {
    pub id: PlayerId,
    pub hand_count: u8,
    pub said_uno: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Clockwise,
    CounterClockwise
}
impl Direction {
    pub fn reverse(&mut self) {
        *self = match self {
            Direction::Clockwise => Direction::CounterClockwise,
            Direction::CounterClockwise => Direction::Clockwise,
        }
    } 
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum GameStatus {
    Running,
    Finished { winner: PlayerId },
    Draw,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Game {
    pub players: Vec<PlayerId>,
    pub player_states: HashMap<PlayerId, PlayerPublicState>,
    pub turn: usize,

    pub draw_pile: Vec<Card>,
    pub direction: Direction,
    
    pub local_deck: Vec<Card>,
    pub played_pile: Vec<Card>,
    
    pub active_color: Color,
    pub status: GameStatus,
    pub last_error: Option<RuleError>
}

impl Game {
    pub fn new(players: Vec<PlayerId>) -> Self {
        let mut player_states = HashMap::new();
        for player_id in &players {
            player_states.insert(player_id.clone(), PlayerPublicState {
                id: player_id.clone(),
                hand_count: 0,
                said_uno: false,
            });
        }
        
        Self {
            players,
            player_states,
            turn: 0,
            draw_pile: vec![],
            direction: Direction::Clockwise,
            local_deck: vec![],
            played_pile: vec![],
            active_color: Color::Red,
            status: GameStatus::Running,
            last_error: None,
        }
    }

    pub fn turn_player_id(&self) -> PlayerId {
        self.players[self.turn % self.players.len()]
    }

    pub fn top_card(&self) -> Option<&Card> {
        self.played_pile.last()
    }
    
    pub fn clear_error(&mut self) {
        self.last_error = None;
    }


    pub fn fail(&mut self, error: RuleError) -> bool {
        self.last_error = Some(error);
        false
    }

    pub fn player(&self, id: PlayerId) -> Option<&Player> {
        // self.players.iter().find(|player| player.id == id)
        None
    }
}

/// Gera o deck de cartas completo.
pub fn generate_deck() -> Vec<Card> {
    let mut deck = vec![];

    let colors = [Color::Red, Color::Green, Color::Blue, Color::Yellow];
    for color in colors {
        deck.push(Card::Number { color, value: 0 });
        
        for value in 1..=9 {
            deck.push(Card::Number { color, value });
            deck.push(Card::Number { color, value });
        }

        for _ in 0..2 {
            deck.push(Card::Skip { color });
        }
        for _ in 0..2 {
            deck.push(Card::Reverse { color });
        }
        for _ in 0..2 {
            deck.push(Card::DrawTwo { color });
        }
    }

    for _ in 0..4 {
        deck.push(Card::Wild);
        deck.push(Card::WildDrawFour);
    }

    deck
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serialize_cards() {
        let cards = vec![
            Card::Number { color: Color::Red, value: 5 },
            Card::Skip { color: Color::Green },
            Card::Reverse { color: Color::Blue },
            Card::DrawTwo { color: Color::Yellow },
            Card::Wild,
            Card::WildDrawFour,
        ];

        let json = serde_json::to_string(&cards).unwrap();
        println!("{json}");
        let deserialized_cards: Vec<Card> = serde_json::from_str(&json).unwrap();

        assert_eq!(cards, deserialized_cards);       
    }

    #[test]
    fn generate_game_deck() {
        let deck = generate_deck();
        println!("{deck:?}");
        assert_eq!(deck.len(), 108);
    }
}

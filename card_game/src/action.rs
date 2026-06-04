use serde::{Deserialize, Serialize};
use vector_clock::VectorClock;

use crate::game::{Card, Color, Game, GameStatus, PlayerId};


pub trait Command {
    fn execute(&self, context: &mut Game) -> bool;
    fn undo(&self, game: &mut Game);
}

pub struct Action {
    pub timestamp: VectorClock,
    pub command: Box<dyn Command>,
}

pub struct CommandHistory {
    history: Vec<Action>,
}

impl CommandHistory {
    pub fn new() -> Self {
        Self {
            history: Vec::new(),
        }
    }

    pub fn execute<C>(&mut self, game: &mut Game, action: Action) -> bool
    where C: Command + 'static {
        if action.command.execute(game) {
            self.history.push(action);
            return true;
        }
        return false;
    }
    
    pub fn undo(&mut self, game: &mut Game) -> Option<Action> {
        let action = self.history.pop()?;
        action.command.undo(game);
        Some(action)
    }
}

pub struct PlayCardCommand {
    player_id: PlayerId,
    card: Card,
    chosen_color: Option<Color>,
    backup: Option<Game>
}

impl PlayCardCommand {
    pub fn new(player_id: PlayerId, card: Card, chosen_color: Option<Color>) -> Self {
        Self {
            player_id,
            card,
            chosen_color,
            backup: None,
        }
    }
}

impl Command for PlayCardCommand {
    fn execute(&self, game: &mut Game) -> bool {
        if game.status != GameStatus::Running {
            return game.fail(RuleError::GameAlreadyFinished);
        }
        if game.turn_player_id() != self.player_id {
            return game.fail(RuleError::NotPlayersTurn);
        }

        let Some(top_card) = game.top_card() else {
            return game.fail(RuleError::EmptyPile);
        };

        if !self.card.can_play_on(top_card) {
            return game.fail(RuleError::IllegalMove);
        }

        if self.card.needs_color_choice() && self.chosen_color.is_none() {
            return game.fail(RuleError::MissingChosenColor);
        }

        let Some(player) = game.player(self.player_id) else {
            return game.fail(RuleError::UnknownPlayer)
        };

        if player.num_cards.len() == 0 {
            return game.fail(RuleError::IllegalMove);
        }

        game.clear_error();

        true
    }

    fn undo(&self, game: &mut Game) {
    }
}


#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RuleError {
    GameAlreadyFinished,
    NotPlayersTurn,
    EmptyPile,
    IllegalMove,
    MissingChosenColor,
    UnknownPlayer,
}


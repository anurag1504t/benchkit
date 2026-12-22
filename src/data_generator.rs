use fake::{Fake, Faker};
use fake::faker::name::en::Name;
use fake::faker::internet::en::SafeEmail;
use fake::faker::company::en::CompanyName;
use fake::faker::lorem::en::Sentence;
use rand::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserRecord {
    pub name: String,
    pub email: String,
    pub age: i32,
    pub score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductRecord {
    pub name: String,
    pub description: String,
    pub price: i32,
    pub category: String,
    pub stock: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderRecord {
    pub user_id: i32,
    pub product_id: i32,
    pub quantity: i32,
    pub total_price: i32,
}

pub struct DataGenerator {
    rng: rand::rngs::ThreadRng,
}

impl Default for DataGenerator {
    fn default() -> Self {
        Self::new()
    }
}

impl DataGenerator {
    pub fn new() -> Self {
        Self {
            rng: rand::thread_rng(),
        }
    }

    pub fn generate_user(&mut self) -> UserRecord {
        UserRecord {
            name: Name().fake(),
            email: SafeEmail().fake(),
            age: self.rng.gen_range(18..80),
            score: self.rng.gen_range(0..1000),
        }
    }

    pub fn generate_users(&mut self, count: usize) -> Vec<UserRecord> {
        (0..count).map(|_| self.generate_user()).collect()
    }

    pub fn generate_product(&mut self) -> ProductRecord {
        let categories = ["Electronics", "Clothing", "Food", "Books", "Toys", "Sports"];
        ProductRecord {
            name: format!("{} {}", CompanyName().fake::<String>(), Faker.fake::<String>()),
            description: Sentence(5..10).fake(),
            price: self.rng.gen_range(10..10000),
            category: categories[self.rng.gen_range(0..categories.len())].to_string(),
            stock: self.rng.gen_range(0..1000),
        }
    }

    pub fn generate_products(&mut self, count: usize) -> Vec<ProductRecord> {
        (0..count).map(|_| self.generate_product()).collect()
    }

    pub fn generate_order(&mut self, user_count: i32, product_count: i32) -> OrderRecord {
        let product_id = self.rng.gen_range(1..=product_count);
        let quantity = self.rng.gen_range(1..10);
        let price_per_unit = self.rng.gen_range(10..1000);

        OrderRecord {
            user_id: self.rng.gen_range(1..=user_count),
            product_id,
            quantity,
            total_price: quantity * price_per_unit,
        }
    }

    pub fn generate_orders(&mut self, count: usize, user_count: i32, product_count: i32) -> Vec<OrderRecord> {
        (0..count).map(|_| self.generate_order(user_count, product_count)).collect()
    }
}

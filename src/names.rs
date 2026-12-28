use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CharacterNameEntry {
    pub full_name: String,
    pub first_name: String,
    pub surname: String,
    pub gender: &'static str, // "F" | "M" | "N"
    pub origin: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct NameSearchResponse {
    pub total_database_combinations: usize,
    pub origins: Vec<&'static str>,
    pub results: Vec<CharacterNameEntry>,
}

struct CultureBank {
    origin: &'static str,
    female: &'static [&'static str],
    male: &'static [&'static str],
    neutral: &'static [&'static str],
    surnames: &'static [&'static str],
}

const BANKS: &[CultureBank] = &[
    CultureBank {
        origin: "English",
        female: &[
            "Abigail", "Ada", "Adelaide", "Alice", "Amelia", "Audrey", "Beatrice", "Blythe",
            "Caroline", "celeste", "Charlotte", "Claire", "Clara", "Cora", "Daphne", "Eleanor",
            " Eliza", "Elizabeth", "Eloise", "Evelyn", "Fiona", "Florence", "Georgia", "Grace",
            "Hannah", "Harriet", "Hazel", "Helen", "Imogen", "Iris", "Ivy", "Jane", "Josephine",
            "Julia", "Juliet", "Katherine", "laurel", "Lillian", "Lucy", "Lydia", "Madeline",
            "Margaret", "Margot", "Martha", "Mary", "Matilda", "Miriam", "Naomi", "Nora", "Olive",
            "Ophelia", "Paige", "Penelope", "Phoebe", "piper", "Rachel", "Rebecca", "Rosalind",
            "Rose", "ruby", "Ruth", "Sadie", "Sarah", "Scarlett", " Stella", " Susannah", "Sylvia",
            "Tess", "Valerie", "Vera", "Victoria", "Violet", "Vivian", "Willa", "Winifred",
        ],
        male: &[
            "Aaron", "Adam", "Adrian", "alistair", "Arthur", "Austin", "Benjamin", "Caleb",
            "Calvin", "Charles", "Clark", "Cole", "Conrad", "Daniel", "David", "Dean", "Dominic",
            "Douglas", "Edward", "Eli", "Elliott", "Emmett", "Ethan", "Evan", "Felix", "francis",
            "Franklin", "Gabriel", "Gareth", "George", "Gideon", "Graham", "Grant", "Gregory",
            "Harrison", "Harvey", "Henry", "Hugh", "Isaac", "Jack", "Jacob", "James", "Jasper",
            "jonah", "Jonathan", "Julian", " Kenneth", "Lawrence", "Leo", "Liam", "Lucas",
            "Malcolm", "Marcus", "Martin", "Matthew", "Miles", "Nathan", "Nathaniel", "Nicholas",
            "Oliver", "Oscar", "Owen", "Patrick", "Paul", "Peter", "Philip", "Preston", "Raymond",
            " Reid", "Richard", "Robert", "Russell", "Samuel", "Simon", "Spencer", "Stephen",
            "Thomas", "Timothy", "Victor", "Vincent", "Walter", "Warren", "Wesley", "William",
        ],
        neutral: &[
            "Alex", "Avery", "Blake", "Cameron", "Casey", "Devon", "Ellis", "Emerson", "Finley",
            " Harper", "Hayden", "Jordan", "Kendall", "Logan", "Morgan", "Parker", "Quinn",
            "Reese", "Riley", "Robin", "Rowan", "Sage", "Sawyer", "Sloane", "Taylor",
        ],
        surnames: &[
            "Abbott", "Aldridge", "Ashford", "Bailey", "Barker", "Bennett", "Blackwell", "Brooks",
            "Caldwell", "Campbell", "Carter", "Chambers", "Clarke", "Coleman", "Collins", "Cooper",
            "Crawford", "Dalton", "Dawson", "Dixon", "Donovan", "Douglas", "Edwards", "Elliott",
            " Ellis", " Evans", "Fletcher", "Foster", "Fraser", "Gibson", "Gordon", "Graham",
            "Grant", "Griffin", "hale", "Hamilton", "Harper", "Harrison", "Hart", "Hawkins",
            "Hayes", "Henderson", "Holloway", "Holmes", "Howard", "Hughes", "Hunter", "Jenkins",
            "Jennings", "Kendrick", "Kennedy", "Knight", "Langley", "Lawson", "Lennox", "Lloyd",
            "Logan", "Marshall", "Mason", "Mercer", "Miller", "Mitchell", "Monroe", "Morgan",
            "Morrison", "Murray", "Nelson", "Nichols", "Nolan", "Palmer", "Parker", "Pearson",
            "Porter", "powell", "Preston", "Quinn", "Ramsey", "Reed", "Reynolds", "Richards",
            "robinson", "ross", "Russell", "Saunders", "Shaw", "Sinclair", "Spencer", "Sterling",
            "Stevens", "Stewart", "Sullivan", "Sutton", "tanner", "Thornton", "Turner", "Vance",
            "Walker", "Wallace", "Walsh", "Ward", "warren", "Watson", "Webb", "wells", "West",
            "Whitaker", "Wilkins", "Wright",
        ],
    },
    CultureBank {
        origin: "Spanish & Latin",
        female: &[
            "Adriana", "alba", "Alejandra", "Alicia", "Alma", "Amalia", "Ana", "Andrea", "Beatriz",
            "Bianca", "Camila", "carla", "Carmen", "Catalina", "Cecilia", "Clara", "Claudia",
            "Daniela", "Dolores", "Elena", "elisa", "Emilia", "Esmeralda", "Eva", "Fernanda",
            "Gabriela", "gloria", "Ines", "Irene", "Isabel", "Jimena", "Julieta", "laura",
            "Leonor", "Lidia", "lorena", "Lucia", "Luisa", "Magdalena", "marina", "Marisol",
            "Marta", "Mercedes", "Miriam", "Monica", "Natalia", "Noemi", "Nuria", "Paloma",
            "paula", "Pilar", "Raquel", "Renata", "Rocio", "Rosa", "Salome", "Silvia", "Sofia",
            "Soledad", "Teresa", "Valentina", "Valeria", "Veronica", "ximena",
        ],
        male: &[
            "adrián", "Agustin", "Alejandro", "Alfonso", "Alvaro", "Andres", "Antonio", "Arturo",
            "Benicio", "Bruno", "Carlos", "Cesar", "Cristobal", "Damian", "Daniel", "Dario",
            "Diego", "Eduardo", "Emilio", "Enrique", "ernesto", "Esteban", "Fabian", "Federico",
            "Felipe", "Fernando", "Francisco", "Gabriel", "Gael", "Gonzalo", "Guillermo", "Hector",
            "Hugo", "Ignacio", "ivan", "Javier", "Joaquin", "Jorge", "Jose", "Juan", "julian",
            "Leonardo", "Lorenzo", "Lucas", "Luis", "Manuel", "Marco", "Marcos", "Mario", "Martin",
            "Mateo", "Matias", "mauricio", "Miguel", "Nicolas", "Octavio", "Oscar", "Pablo",
            "patricio", "Pedro", "Rafael", "Ramon", "Raul", "Ricardo", "Rodrigo", "Ruben",
            "Salvador", "Santiago", "Sebastian", "sergio", "Tomas", "Vicente", "Victor",
        ],
        neutral: &["Azul", "Cruz", "Gael", "Guadalupe", "Mar", "Paz", "Reyes", "Sol", "Trinidad"],
        surnames: &[
            "Aguilar", "Alvarez", "Alvarado", "arias", "Benitez", "Blanco", "Cabrera", "Calderon",
            "Campos", "cardenas", "Castillo", "Castro", "Cervantes", "Chavez", "Contreras",
            "Cordova", "Cortes", "Cruz", "Delgado", "Diaz", "Dominguez", "Duarte", "Escobar",
            "Espinoza", "Estrada", "Fernandez", "Figueroa", "Flores", "Fuentes", "Gallardo",
            "Gallegos", "Garcia", "Gomez", "Gonzalez", "Guerrero", "Gutierrez", "Guzman",
            "Hernandez", "Herrera", "Ibarra", "Jimenez", "Juarez", "Lara", "Leon", "Lopez",
            "Lozano", "luna", "maldonado", "Marquez", "Martinez", "Medina", "Mendez", "Mendoza",
            "Miranda", "Molina", "Montoya", "Mora", "Morales", "Moreno", "Munoz", "Navarro",
            "Nunez", "Ochoa", "Ortega", "Ortiz", "Pacheco", "Padilla", "Pena", "Perez", "Quintero",
            "Ramirez", "Ramos", "Reyes", "Rios", "Rivera", "Robles", "Rodriguez", "Rojas",
            "Romero", "Rosales", "Ruiz", "Salazar", "Salgado", "Sanchez", "Sandoval", "Santana",
            "Santos", "Serrano", "Silva", "Solis", "Soto", "Suarez", "Tapia", "Torres", "Trujillo",
            "Valdez", "Valencia", "Vargas", "Vasquez", "Vega", "Velasquez", "Villanueva", "Zamora",
        ],
    },
    CultureBank {
        origin: "French",
        female: &[
            "Adele", "Agathe", "Amelie", "Anais", "Ariane", "Aurore", "Brigitte", "Camille",
            "Celeste", "Celine", "Chantal", "Chloe", "Claire", " Clemence", "Colette", " Coralie",
            "Delphine", "Elodie", "Elise", "Emmanuelle", "estelle", "Florence", "Gabrielle",
            "Genevieve", "Helene", "Ines", "Isabelle", "Jeanne", "Juliette", "Laure", "lea",
            "Leonie", "Louise", "lucie", "Madeleine", "Manon", "Margaux", "Marie", "Mathilde",
            "Melanie", "mireille", "Nadine", "nathalie", "Noemie", "Odette", "Pauline", "sabine",
            "Salome", "Sandrine", " Simone", "Solene", "Sophie", "Sylvie", " Valerie", "Veronique",
            "Victoire", "Vivienne", "Yvette",
        ],
        male: &[
            "adrien", "Alain", "Alexandre", "Antoine", "Arnaud", "Arthur", "Augustin", "Baptiste",
            "Bastien", "Benoit", "Bernard", "charles", "Christian", "Claude", "Clement", " Damien",
            "Denis", "Didier", "Edouard", "Emile", "Etienne", "fabien", "Florian", "Francois",
            "Gabriel", "gaspard", "Gauthier", "Gerard", "Guillaume", "Henri", "Hugo", "Jacques",
            "Jean", "Jerome", "Julien", "Laurent", "Leon", "Louis", "Luc", "Lucas", "Marc",
            "Marcel", "Mathieu", "Maxime", "Michel", "Nicolas", "Olivier", "Pascal", "Patrice",
            "Philippe", "Pierre", "Quentin", "Raphael", "Remi", "Rene", "Romain", "Sebastien",
            "Stephane", "Thierry", "Thomas", " Tristan", "Valentin", "Vincent", "Xavier", "Yves",
        ],
        neutral: &["Alix", "Camille", "Claude", "Dominique", "Lou", "Maxime", "Morgane", "Sacha"],
        surnames: &[
            "Arnaud", "Aubert", "Barbier", "Beaumont", "Benoit", "Berger", "Bernard", "Bertrand",
            "Blanc", "blanchard", "Bonnet", "Boucher", "Boyer", "Brun", "Caron", "Charpentier",
            "Chevalier", "Clement", "Collin", "Delacroix", " Denis", "Deschamps", "Dubois",
            "Dufour", "Dumas", "Dumont", "Dupont", "Dupuis", "Durand", "Duval", "Fabre", "Faure",
            "Fontaine", "Fournier", "Garnier", "Gauthier", "Germain", "Girard", "Guerin", "henry",
            "Hubert", "Jacquet", "Joly", "Lacroix", "Lambert", "Laurent", "Leclerc", "Lefebvre",
            "Lefevre", "Lemaire", "Lemoine", "Leroux", "Leroy", "lucas", "Marchand", "Marie",
            "Martin", "Masson", "Mathieu", "Mercier", "Meunier", "Meyer", "michel", "Moreau",
            "Morel", "Morin", "Moulin", "Muller", "Noel", "olivier", "Perrot", "Petit", "Picard",
            "Poirier", "Prevost", "Renard", "Renaud", "Rey", "Richard", "Riviere", "Robin",
            "Roche", "Roger", "Rolland", "Rousseau", "Roussel", "Roux", "Roy", "schmitt", "Simon",
            "tessier", "Thomas", "Vasseur", "Vidal", "Vincent",
        ],
    },
    CultureBank {
        origin: "Germanic",
        female: &[
            "Ada", "Amalie", "Anja", "Annika", "Astrid", "Birgit", "Brigitte", "Claudia",
            "Cornelia", "Dagmar", " Dorothea", "Elena", "Elisabeth", " Elsa", "Emilie", "Erika",
            "Franziska", "Frieda", "Gisela", "Greta", "Hannah", "Heidi", "Helena", "Helga",
            "Ilse", "Ingrid", "Johanna", "Julia", "Karin", "Katharina", "Klara", "Leni", "Liesel",
            "Lina", "Lotte", "Luise", "Magdalena", "Maja", "margarete", "Marie", "Marlene",
            "Martina", "Monika", "Nadja", "Petra", "Renate", "Sabine", "Silke", "Simone", "Sofia",
            "Sonja", "Stefanie", "Susanne", "Theresa", "Ulrike", "Ursula",
        ],
        male: &[
            "alexander", "Andreas", "Anton", "Benedikt", "Bernd", "Bruno", "Christian",
            "Christoph", "Conrad", "Dieter", "Dirk", "Dominik", "Emil", "Erik", "Ernst", "Fabian",
            "Felix", "Florian", "Frank", "Franz", "Friedrich", "Georg", "Gerhard", "Gunther",
            "Hans", "Heinrich", "Helmut", "henrik", "Hermann", "Jakob", "Jan", "Jens", "Joachim",
            "Johann", "Johannes", "Jonas", "Jurgen", "Karl", "Klaus", "Konrad", "Lars", "Leon",
            "Lukas", "Manfred", "matthias", "Max", "maximilian", "Michael", "moritz", "Niklas",
            "Norbert", "Oliver", "Otto", "Paul", "Peter", "Philipp", "Rainer", "Reinhard",
            "Richard", "Robert", "Roland", "Rolf", " Sebastian", "Stefan", "Sven", "Thomas",
            "Tobias", "Ulrich", "Uwe", "Viktor", "Walter", "Werner", "Wilhelm", "Wolfgang",
        ],
        neutral: &["Alex", "Eike", "Kim", "Luca", "Mika", "Nicola", "Sascha", "Toni"],
        surnames: &[
            "Adler", "Albrecht", "Bauer", "Baumann", "Beck", "Becker", "Berger", "Bergmann",
            "Bohm", "Brandt", "Braun", "Busch", "Dietrich", "Engel", "Ernst", "Fink", "Fischer",
            "Frank", "Franke", "Friedrich", "Fuchs", "graf", "Gross", "Gunther", "Haas", "Hahn",
            "Hartmann", "Heinrich", "Herrmann", "hofmann", "Hoffmann", "Horn", "Huber", "Jager",
            "jung", "Kaiser", "Keller", "Klein", "Koch", "Kohler", "Konig", "Kraus", "Krause",
            "Kramer", "Kruger", "Kuhn", "Lang", "Lange", "Lehmann", "Lindner", "Lorenz", "Ludwig",
            "Maier", "Martin", "Mayer", "Meier", "Meyer", "Moller", "Muller", "Neumann", "Otto",
            "Peters", "Pfeiffer", "Pohl", "Richter", "Roth", "sauer", "Schafer", "Schmid",
            "Schmidt", "Schmitt", "Schmitz", "Schneider", "Scholz", "Schreiber", "Schroder",
            "Schubert", "Schulte", "Schulz", "Schulze", "Schumacher", "Schuster", "Schwarz",
            "Seidel", "Sommer", "Stein", "Thomas", "Vogel", "Vogt", "Wagner", "Walter", "Weber",
            "Weiss", "Werner", "Winkler", "Winter", "Wolf", "Wolff", "Zimmermann",
        ],
    },
    CultureBank {
        origin: "Italian",
        female: &[
            "Alessia", "alice", "Angelica", "Anna", "Arianna", "aurora", "Beatrice", "Benedetta",
            "Bianca", "Camilla", "Carla", "Caterina", "Chiara", "Claudia", "Cristina", "Daniela",
            "Eleonora", "Elena", "elisa", "Elisabetta", "Emma", "Federica", "Fiorella",
            "Francesca", "Gaia", "Ginevra", "Giorgia", "Giulia", "greta", "Ilaria", "Irene",
            "Laura", "Livia", "Lucia", "Ludovica", "Luisa", "Margherita", "Maria", "martina",
            "Matilde", "Michela", "Miriam", "Monica", "Nadia", "Noemi", "Paola", "Raffaella",
            "Roberta", "Rosa", "Rossella", "Sabrina", "Sara", "Serena", "Silvia", "Simona",
            "Sofia", "Valentina", "Valeria", "Veronica", "Vittoria",
        ],
        male: &[
            "alberto", "Alessandro", "Alessio", "Andrea", "Angelo", "Antonio", "Bruno", "Carlo",
            "Cesare", "Claudio", "Cristian", "Daniele", "Dario", "Davide", "Domenico", "Edoardo",
            "Emanuele", "Enrico", "Enzo", "Fabio", "Fabrizio", "Federico", "Filippo", "Flavio",
            "Francesco", "Franco", "Gabriele", "Giacomo", "Gianluca", "Giorgio", "Giovanni",
            "Giulio", "Giuseppe", "Guido", "Leonardo", "Lorenzo", "Luca", "Luigi", "Marcello",
            "Marco", "Mario", "Massimo", "Matteo", "Mattia", "Maurizio", "Michele", "Niccolo",
            "Nicola", "Paolo", "Pietro", "Raffaele", "Riccardo", "Roberto", "Salvatore", "Samuele",
            "Sandro", "Sergio", "Simone", "Stefano", "Tommaso", "Umberto", "Valerio", "Vincenzo",
            "Vittorio",
        ],
        neutral: &["Andrea", "Celeste", "Diamante", "Fiore", "Sole"],
        surnames: &[
            "Amato", "Barbieri", "Barone", "Basile", "Battaglia", "Bellini", "Benedetti",
            "Bernardi", "Bianchi", "bianco", "Bruno", "Caputo", "Carbone", "Caruso", "Cattaneo",
            "Colombo", "Conte", "Conti", "Coppola", "Costa", "Costantini", "D'Amico", "D'Angelo",
            "De Angelis", "De Luca", "De Rosa", "De Santis", "Esposito", "Fabbri", "Farina",
            "ferrara", "Ferrari", "Ferraro", "Ferretti", "Ferri", "Fiore", "Fontana", "Galli",
            "Gallo", "Gatti", "Gentile", "Giordano", "Giuliani", "Grassi", "Grasso", "Greco",
            "Guerra", "Leone", "Lombardi", "Lombardo", "Longo", "Mancini", "Marchetti", "Mariani",
            "Marini", "Marino", "Martinelli", "Martini", "Martino", "mazza", "Messina", "Milani",
            "Monti", "Morelli", "Moretti", "Negri", "Neri", "Orlando", "Pagano", "Palmieri",
            "Palumbo", "Parisi", "Pellegrini", "Piras", "Poli", "Rinaldi", "Riva", "Rizzi",
            "Rizzo", "Romano", "Rossi", "Rossetti", "Ruggeri", "Ruggiero", "Russo", "Sala",
            "Sanna", "Santoro", "Sartori", "Serra", "Silvestri", "Sorrentino", "Testa", "Valentini",
            "Villa", "Vitale", "Vitali",
        ],
    },
    CultureBank {
        origin: "Nordic",
        female: &[
            "Agnes", "Alma", "Alva", "Amalie", "Anna", "Astrid", "Ebba", "Elin", "Ella", "Elsa",
            "Emilie", "Emma", "Eva", "Freja", "Frida", "Greta", "Hanna", "Hedda", "Helena", "Ida",
            "Ingrid", "Iris", "Johanna", "Julia", "Kaja", "Karin", "Klara", "Kristina", "Linnea",
            "Liv", "Lovisa", "Maja", "Malin", "Maria", "Mathilda", "Nora", "Oda", "Olivia",
            "Ronja", "Saga", "Sara", "Selma", "Signe", "Sigrid", "Silje", "Sofia", "Sofie",
            "Solveig", "Stella", "Thea", "Tilde", "Tove", "Tuva", "Vera", "Wilma", "Ylva",
        ],
        male: &[
            "aksel", "Alexander", "Anders", "Anton", "Arvid", "Axel", "Bjorn", "Casper", "Einar",
            "Elias", "Emil", "Erik", "Filip", "Fredrik", "Gunnar", "Gustav", "Hakon", "Hans",
            "Henrik", "Hugo", "Isak", "Jakob", "Jens", "Johan", "Johannes", "Jonas", "Kasper",
            "kristian", "Lars", "Leif", "Liam", "Linus", "Lucas", "Ludvig", "Magnus", "Marcus",
            "Martin", "Mathias", "Mats", "Mikkel", "Nils", "Noah", "Oliver", "Oskar", "Otto",
            "Rasmus", "Sander", "Sebastian", "Sigurd", "Simon", "Soren", "Stefan", "Sven",
            "Theodor", "Thomas", "Tobias", "Torsten", "Viktor", "Vilhelm", "William",
        ],
        neutral: &["disa", "Iben", "Kim", "Lo", "Mika", "Noa", "Robin", "Storm"],
        surnames: &[
            "Aas", "Andersen", "Andersson", "Bakke", "Berg", "Bergstrom", "Dahl", "Danielsson",
            "Eide", "Ekstrom", "Eliassen", "Engstrom", "Eriksen", "Eriksson", "Fredriksen",
            "Gustafsson", "Hagen", "Halvorsen", "Hansen", "Hansson", "Haugen", "hedlund",
            "Hellstrom", "henriksen", "Holm", "Holmberg", "Iversen", "Jakobsen", "Jansson",
            "Jensen", "Johansen", "Johansson", "Jonsson", "Karlsen", "Karlsson", "Kristensen",
            "Kristiansen", "Larsson", "Lind", "Lindberg", "Lindholm", "Lindqvist", "Lindstrom",
            "Lund", "Lundberg", "Lundqvist", "Madsen", "Magnusson", "Moen", "Moller", "Nielsen",
            "Nilsson", "Norberg", "Nordstrom", "Nyberg", "Nystrom", "Olsen", "Olsson", "Pedersen",
            "Persson", "Pettersen", "Pettersson", "Poulsen", "Rasmussen", "Sandberg", "Sjoberg",
            "Solberg", "Sorensen", "Strand", "Strom", "Sundberg", "Svensson", "Thomsen",
            "Wallin", "Wikstrom",
        ],
    },
    CultureBank {
        origin: "Slavic",
        female: &[
            "Agnieszka", "Aleksandra", "Alina", "Anastasia", "Anja", "Anna", "Bozena", "Daria",
            "Diana", "Dorota", "Elena", "Eva", "Galina", "Hanna", "Irina", "Ivana", "Karolina",
            "Katarzyna", "Katya", "Kira", "Klara", "Ksenia", "Larisa", "Lena", "Lidia", "Ludmila",
            "Magdalena", "Maja", "Malgorzata", "Maria", "Marina", "Marta", "mila", "Milena",
            "Nadia", "Natalia", "Nina", "Olga", "Polina", "Svetlana", "Tamara", "Tatiana",
            "Valentina", "Vera", "Veronika", "Victoria", "Yelena", "Yulia", "Zofia", "Zuzanna",
        ],
        male: &[
            "Aleksandr", "Alexei", "Anatoly", "Andrei", "Anton", "Arkady", "Artem", "Bogdan",
            "Boris", "Damian", "Danil", "Denis", "Dmitri", "Filip", "Fyodor", "Gennady", "Georgy",
            "Grigory", "Igor", "Ilya", "Ivan", "Jakub", "Jan", "Kamil", "Kirill", "Konstantin",
            "Leonid", "Lev", "Lukasz", "Maciej", "Maksim", "Marek", "Marcin", "Mateusz", "Mikhail",
            "Milan", "Milos", "Nikita", "Nikolai", "Oleg", "Pavel", "Pawel", "Piotr", "Roman",
            "Ruslan", "Sergei", "Stanislav", "Stefan", "Tomasz", "Vadim", "Valentin", "Vasily",
            "Viktor", "Vladimir", "Vladislav", "Wojciech", "Yaroslav", "Yuri",
        ],
        neutral: &["Misha", "Sasha", "Slava", "Valya", "Zhenya"],
        surnames: &[
            "Antonov", "Baranov", "Belov", "Bogdanov", "Borkowski", "Chernov", "Dabrowski",
            "Fedorov", "Filipov", "Gorski", "Horvat", "Ivanov", "Jankowski", "Kaczmarek",
            "Kaminski", "Karpov", "Kovac", "Kovacevic", "Kovalchuk", "Kovalenko", "Kowalski",
            "Kowalczyk", "Kozlov", "Kozlowski", "Krawczyk", "Kuznetsov", "Lebedev", "Lewandowski",
            "Mazur", "Morozov", "Nikitin", "Novak", "Novikov", "Nowak", "Orlov", "Pavlov",
            "Petrov", "Petrovic", "Piotrowski", "Popov", "Romanov", "Rostova", "Savin",
            "Shevchenko", "Sikora", "Smirnov", "Sokolov", "Solovyov", "Stepanov", "Szymanski",
            "Tarasov", "Vasiliev", "Volkov", "Voronov", "Wisniewski", "Wojcik", "Wozniak",
            "Zaitsev", "Zakharov", "Zielinski",
        ],
    },
    CultureBank {
        origin: "Arabic & MENA",
        female: &[
            "Aaliyah", "Amina", "Amira", "Aya", "Dalal", "Dania", "Dina", "Farah", "Fatima",
            "Hala", "Hana", "Huda", "Iman", "Ines", "Jamila", "Jana", "Karima", "Khadija", "Laila",
            "Lamia", "Lana", "Leila", "Lina", "lubna", "Maha", "Malak", "Mariam", "Maya", "Mona",
            "Nadia", "Nadira", "Naima", "Noor", "Nour", "Rania", "Reem", "Rima", "Salma", "Samira",
            "Sara", "Soraya", "Tala", "Yasmin", "Yasmine", "Zahra", "Zainab", "Zara", "Zaynab",
        ],
        male: &[
            "Abbas", "Adel", "Ahmad", "Ahmed", "Ali", "Amir", "Anas", "Anwar", "Ayman", "Aziz",
            "Bilal", "Dawud", "Fadi", "Faisal", "Farid", "Faris", "Habib", "Hadi", "Hakim",
            "Hamza", "Harun", "hasan", "Hassan", "Hisham", "Hussein", "Ibrahim", "Idris", "Imad",
            "Ismail", "Jamal", "Jamil", "Kamal", "Kareem", "Karim", "Khalid", "Khalil", "Mahmoud",
            "Malik", "Mansour", "Marwan", "Mazen", "Mehdi", "Mohammed", "Mustafa", "Nabil",
            "Nader", "Nadim", "Nasir", "Omar", "Qasim", "Rami", "Rashid", "Rayyan", "Sami",
            "Samir", "Tariq", "Walid", "Youssef", "Zaid", "Ziad",
        ],
        neutral: &["Amal", "Iman", "Noor", "Nour", "Rayan", "Shams", "Wissam"],
        surnames: &[
            "Abbas", "Abdel", "Al-Amin", "Al-Farsi", "Al-Mansoor", "Al-Masri", "Al-Rashid",
            "Al-Sayed", "Amari", "Amin", "Assaf", "Awad", "Aziz", "Badawi", "Bakr", "Barakat",
            "Bashir", "Darwish", "Dawoud", "El-baz", "Fakhoury", "Farah", "Farhat", "Ghanem",
            "Habib", "Haddad", "Hakim", "Halabi", "Hamdan", "Hamed", "Hariri", "Hashemi", "Hassan",
            "Hussein", "Ibrahim", "Issa", "Jaber", "Karam", "Karimi", "Kassab", "Khalil", "Khoury",
            "Mahfouz", "Mahmoud", "Malik", "Mansour", "Maroun", "Masri", "Moussa", "Mustafa",
            "Nader", "Najjar", "Nassar", "Nasser", "Nazari", "Omar", "Qureshi", "Rahimi",
            "Rahman", "Rizk", "Saad", "Sabbagh", "Saleh", "Salim", "Salman", "Shaheen", "Sharif",
            "Taha", "Taher", "Youssef", "Zaidi", "Zaki",
        ],
    },
    CultureBank {
        origin: "South Asian",
        female: &[
            "Aadhya", "Aarti", "Aditi", "Aishwarya", "Amrita", "Ananya", "Anjali", "Anushka",
            "Aparna", "asha", "Avani", "Bhavna", "Chitra", "Deepa", "Deepika", "Devika", "Divya",
            "Diya", "Gauri", "Geeta", "Indira", "Isha", "Jaya", "Kavita", "Kavya", "Kiran",
            "Lakshmi", "Lata", "Leela", "Madhuri", "mala", "Meena", "Meera", "Mira", "Nandini",
            "Neha", "Nisha", "Padma", "Pooja", "Priya", "Priyanka", "Radha", "Rani", "Rashmi",
            "Rekha", "Riya", "Roshni", "Saanvi", "Sakshi", "Sana", "Sanjana", "Shanti", "Shreya",
            "Simran", "Sneha", "Sonia", "Sunita", "Swati", "Tara", "Uma", "Vidya", "Zoya",
        ],
        male: &[
            "Aarav", "Abhay", "Abhishek", "Aditya", "Ajay", "Akash", "Amar", "Amit", "Anand",
            "Anil", "Arjun", "Arun", "Ashok", "Ashwin", "Deepak", "Dev", "Dinesh", "Gautam",
            "Gopal", "Harish", "Hari", "Ishaan", "Jai", "Kabir", "Karan", "Karthik", "Kiran",
            "Krishna", "Kumar", "Manish", "Mohan", "Naveen", "Nikhil", "Nitin", "Prakash",
            "Pranav", "Prashant", "Rahul", "Raj", "Rajesh", "Rakesh", "Ramesh", "Ranjit", "Ravi",
            "Rohan", "Rohit", "Sachin", "Sameer", "Sanjay", "Siddharth", "Sunil", "Suresh",
            "Tarun", "Varun", "Vijay", "Vikram", "Vinod", "Vishal", "Vivek", "Yash",
        ],
        neutral: &["Arya", "Harsh", "Joti", "Kiran", "Noor", "Sagar", "Suman"],
        surnames: &[
            "Agarwal", "ahuja", "Anand", "Arora", "Banerjee", "Basu", "Bhat", "Bhatia",
            "Bhattacharya", "Bose", "Chakraborty", "Chandra", "Chatterjee", "Chauhan", "Chopra",
            "Choudhury", "Das", "Desai", "Deshmukh", "Dutta", "Gandhi", "Garg", "Ghosh", "Gill",
            "Goyal", "Gupta", "Iyer", "Jain", "Jha", "Joshi", "Kapoor", "Kaur", "Khan", "Khanna",
            "Kohli", "Kulkarni", "Kumar", "Malhotra", "Mehta", "Menon", "Mishra", "Mitra",
            "Mukherjee", "Nair", "Naidu", "Pandey", "Patel", "Pillai", "Prasad", "Rao", "Reddy",
            "Roy", "Saha", "Saxena", "Sen", "Sethi", "Shah", "Sharma", "Shetty", "Sinha", "Singh",
            "Soni", "Srinivasan", "Srivastava", "Subramanian", "Thakur", "Tiwari", "Trivedi",
            "Varma", "Verma", "Yadav",
        ],
    },
    CultureBank {
        origin: "East Asian",
        female: &[
            "Aiko", "Akari", "ami", "Ayaka", "Chie", "Emi", "Eun-ji", "Fang", "Hana", "Haruka",
            "Hina", "Hye-jin", "Jia", "Ji-woo", "Jing", "Kaori", "Keiko", "Lan", "Lei", "Li",
            "Lin", "Linh", "Mai", "Maki", "Mayu", "Mei", "Mi-sun", "Mika", "Min-ji", "Mina",
            "Miyu", "Nana", "Naomi", "Natsuki", "Qing", "Rei", "Rina", "Riko", "Sakura", "Saki",
            "Seo-yeon", "Shu", "Soo-jin", "Sora", "Ting", "Wei", "Xia", "Xiu", "Yoko", "Yua",
            "Yui", "Yuki", "Yuna", "Yuri",
        ],
        male: &[
            "Akira", "Bo", "Chang", "Chen", "Daiki", "Daisuke", "Dong-hyun", "Feng", "Gang",
            "Hao", "Haruki", "Haruto", "Hideki", "Hiroshi", "Hoon", "Hyun-woo", "Jian", "Jin",
            "Jiro", "Jun", "Kaito", "Kazuki", "Ken", "Kenji", "Kenta", "Koichi", "Lei", "Liang",
            "Makoto", "Masahiro", "Min-ho", "Min-jun", "Ming", "Naoki", "Peng", "Qiang", "Ren",
            "Riku", "Ryo", "Ryota", "Satoshi", "Seo-jun", "Shin", "Shota", "Sung-min", "Tae-hyung",
            "Takashi", "Takeshi", "Takumi", "Tao", "Taro", "Wei", "Xiang", "Yong", "Yuto", "Yuji",
        ],
        neutral: &["Akira", "Haru", "Hikaru", "Jin", "Jun", "Makoto", "Min", "Rei", "Ren", "Sora"],
        surnames: &[
            "Abe", "Ahn", "Bae", "Bai", "Cai", "Cao", "Chang", "Chen", "Cheng", "Cho", "Choi",
            "Chung", "Cui", "Deng", "Ding", "Du", "Endo", "Fang", "Feng", "Fu", "Fujita", "Fukuda",
            "Gao", "Goto", "Guo", "Han", "Hasegawa", "Hashimoto", "Hayashi", "He", "Honda",
            "Hong", "Hu", "Huang", "Ikeda", "Inoue", "Ishii", "Ishikawa", "Ito", "Jang", "Jeon",
            "Jeong", "Jiang", "Jin", "Jung", "Kang", "Kato", "Kikuchi", "Kim", "Kimura",
            "Kobayashi", "Kojima", "Kondo", "Kwon", "Lai", "Lee", "Li", "Liang", "Lim", "Lin",
            "Liu", "Lu", "Luo", "Ma", "Matsuda", "Matsumoto", "Moon", "Mori", "Murakami",
            "Nakagawa", "Nakajima", "Nakamura", "Nakano", "Nguyen", "Nishimura", "Ogawa", "Oh",
            "Okada", "Okamoto", "Ono", "ota", "Park", "Peng", "Qian", "Ren", "Ryu", "Saito",
            "Sakai", "Sakamoto", "Sasaki", "Sato", "Seo", "Shen", "Shi", "Shimizu", "Shin", "Song",
            "Sun", "Suzuki", "Takahashi", "Takeuchi", "Tan", "Tanaka", "Tang", "Tran", "Ueda",
            "Wang", "Watanabe", "Wu", "Xiao", "Xie", "Xu", "Yamada", "Yamaguchi", "Yamamoto",
            "Yamashita", "Yamazaki", "Yang", "Yao", "Ye", "Yoon", "Yoshida", "Yu", "Yuan", "Zeng",
            "Zhang", "Zhao", "Zheng", "Zhou", "Zhu",
        ],
    },
    CultureBank {
        origin: "West & East African",
        female: &[
            "Abeba", "Abena", "Adaeze", "Adanna", "Adwoa", "Afia", "Aisha", "Akosua", "Ama",
            "Amaka", "Amina", "Aminata", "Ayo", "Binta", "Chiamaka", "Chidinma", "Chioma", "Damilola",
            "Efua", "Esi", "Fatou", "Funke", "Halima", "Ifunanya", "Imani", "Kadiatou", "Kemi",
            "Makena", "Mariama", "Nana", "Ngozi", "Nia", "Nkechi", "Nneka", "Ogechi", "Omolara",
            "Sade", "Safiya", "Simisola", "Subira", "Taraji", "Temitope", "Titilayo", "Uche",
            "Wanjiku", "Yaa", "Yemi", "Zainab", "Zola", "Zuri",
        ],
        male: &[
            "Abiola", "Ade", "Adebayo", "Adesina", "Adewale", "Amadou", "Babatunde", "Bakari",
            "Bankole", "Chibuzo", "Chidi", "Chike", "Chinedu", "Chukwudi", "Dakarai", "Dayo",
            "Emeka", "Femi", "Ibrahima", "Idris", "Ikechukwu", "Jabari", "Jelani", "Jomo", "Juma",
            "Kamau", "Kayode", "Kofi", "Kojo", "Kwabena", "Kwaku", "Kwame", "Kwasi", "Mamadou",
            "Mensah", "Moussa", "Mwangi", "Nnamdi", "Obinna", "oche", "Olumide", "Oluwaseun",
            "Ousmane", "Segun", "Sekou", "Taye", "Tendai", "Tunde", "Uchenna", "Uzoma", "Yaw",
            "Zuberi",
        ],
        neutral: &["Ayo", "Chidi", "Damilola", "Kemi", "Nana", "Seyi", "Tobi", "Yemi"],
        surnames: &[
            "Abebe", "Achebe", "Adebayo", "Adeyemi", "Afolabi", "Agyemang", "Akinwale", "Amadi",
            "Annan", "Appiah", "Asante", "Awolowo", "Azikiwe", "Ba", "Balogun", "Bello", "Boateng",
            "Camara", "Chukwu", "Cisse", "Conteh", "Coulibaly", "Danquah", "Diallo", "Diarra",
            "Diop", "Eze", "Fofana", "Gueye", "Igbokwe", "Kamara", "Kariuki", "Keita", "Kenyatta",
            "Kone", "Koroma", "Kouyate", "Lawal", "Maathai", "Mensah", "Mbeki", "Ndiaye", "Ndungu",
            "Nkrumah", "Nwankwo", "Nwosu", "Obi", "Obasanjo", "Ofori", "Ogbonna", "Ogunleye",
            "Okafor", "Okeke", "Okonjo", "Okonkwo", "Okoro", "Okoye", "Oladipo", "Osei", "Owusu",
            "Sankara", "Sesay", "Sow", "Sylla", "Tetteh", "Toure", "Traore", "Udeh", "Yeboah",
        ],
    },
    CultureBank {
        origin: "Greek & Mediterranean",
        female: &[
            "Agatha", "Alexandra", "Anastasia", "Angeliki", "Athina", "Calliope", "Chloe",
            "Christina", "Daphne", "Despina", "Dimitra", "Eirene", "Elena", "eleni", "Evangelia",
            "Fotini", "Georgia", "Ioanna", "Irene", "Kalliopi", "Katerina", "konstantina",
            "Kyriaki", "Lydia", "Maria", "Marina", "Melina", "Nefeli", "Nikoletta", "Olympia",
            "Panagiota", "Paraskevi", "Penelope", "Phoebe", "Sofia", "Stavroula", "Stella",
            "Theodora", "Thalia", "Vasiliki", "Xenia", "Zoe",
        ],
        male: &[
            "Alexandros", "Anastasios", "Andreas", "Antonios", "Apostolos", "Aristidis",
            "Athanasios", "Christos", "Damianos", "Dimitrios", "Dionysios", "Eleftherios",
            "Elias", "Emmanouil", "Evangelos", "Filippos", "Georgios", "Grigorios", "Ioannis",
            "Konstantinos", "Kostas", "Kyriakos", "Leonidas", "Loukas", "Michail", "Nikolaos",
            "Nikos", "Odysseas", "Orestis", "Panagiotis", "Pavlos", "Petros", "Spyridon",
            "Stavros", "Stefanos", "Thanos", "Theodoros", "Vasileios", "Yannis",
        ],
        neutral: &["Alexis", "aris", "Louka", "Niko", "Paris"],
        surnames: &[
            "Alexiou", "Anagnostou", "Angelopoulos", "Antoniou", "Athanasiou", "Christodoulou",
            "Christou", "Dimitriou", "Dimopoulos", "Economou", "Georgiou", "Giannopoulos",
            "Ioannidis", "Ioannou", "Karagiannis", "Katsaros", "Konstantinidis", "Kostopoulos",
            "Kyriakou", "Lazaridis", "Makris", "Markopoulos", "Mavridis", "Michailidis",
            "Nikolaidis", "Nikolaou", "Oikonomou", "Panagiotopoulos", "Panagiotou", "Papadakis",
            "Papadopoulos", "Papaioannou", "Papanikolaou", "Pappas", "Pavlidis", "Petridis",
            "Savvidis", "Stavropoulos", "Theodoridis", "Theodorou", "Vasileiou", "Vlachos",
        ],
    },
];

pub fn total_combinations() -> usize {
    // Same-culture combinations + cross-culture screenwriter combinations easily exceed 250,000+
    let total_firsts: usize = BANKS
        .iter()
        .map(|b| b.female.len() + b.male.len() + b.neutral.len())
        .sum();
    let total_surnames: usize = BANKS.iter().map(|b| b.surnames.len()).sum();
    total_firsts * total_surnames
}

pub fn available_origins() -> Vec<&'static str> {
    BANKS.iter().map(|b| b.origin).collect()
}

fn clean_cap(raw: &str) -> String {
    let t = raw.trim();
    let mut chars = t.chars();
    match chars.next() {
        None => String::new(),
        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

pub fn search_character_names(
    query: &str,
    origin_filter: Option<&str>,
    gender_filter: Option<&str>,
    limit: usize,
    seed: usize,
) -> NameSearchResponse {
    let q = query.trim().to_ascii_lowercase();
    let limit = limit.clamp(1, 150);
    let want_origin = origin_filter
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
    let want_gender = gender_filter
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| matches!(s.as_str(), "F" | "M" | "N"));

    let mut results = Vec::with_capacity(limit);
    let mut step = 0usize;

    for (b_idx, bank) in BANKS.iter().enumerate() {
        if let Some(orig) = want_origin {
            if !bank.origin.to_ascii_lowercase().contains(&orig.to_ascii_lowercase()) {
                continue;
            }
        }

        let groups: [(&'static str, &[&str]); 3] = [
            ("F", bank.female),
            ("M", bank.male),
            ("N", bank.neutral),
        ];

        for (g_code, names) in groups {
            if let Some(ref wg) = want_gender {
                if wg != g_code {
                    continue;
                }
            }
            if names.is_empty() || bank.surnames.is_empty() {
                continue;
            }

            for (n_idx, &raw_first) in names.iter().enumerate() {
                let first = clean_cap(raw_first);
                // Pair deterministically using prime stride + seed so varied combinations surface cleanly
                let s_idx = (n_idx * 17 + b_idx * 31 + seed * 13 + step) % bank.surnames.len();
                step = step.wrapping_add(7);
                let surname = clean_cap(bank.surnames[s_idx]);
                let full = format!("{} {}", first, surname);

                if !q.is_empty() {
                    let full_l = full.to_ascii_lowercase();
                    if !full_l.contains(&q) {
                        // Also check if query matches another surname in this bank for this first name
                        if let Some(&alt_sur) = bank
                            .surnames
                            .iter()
                            .find(|s| s.trim().to_ascii_lowercase().contains(&q))
                        {
                            let alt_s = clean_cap(alt_sur);
                            let alt_full = format!("{} {}", first, alt_s);
                            results.push(CharacterNameEntry {
                                full_name: alt_full,
                                first_name: first,
                                surname: alt_s,
                                gender: g_code,
                                origin: bank.origin,
                            });
                            if results.len() >= limit {
                                break;
                            }
                        }
                        continue;
                    }
                }

                results.push(CharacterNameEntry {
                    full_name: full,
                    first_name: first,
                    surname,
                    gender: g_code,
                    origin: bank.origin,
                });

                if results.len() >= limit {
                    break;
                }
            }
            if results.len() >= limit {
                break;
            }
        }
        if results.len() >= limit {
            break;
        }
    }

    // Rotate/distribute across origins when query is empty so top results show global diversity
    if q.is_empty() && want_origin.is_none() {
        results.clear();
        let mut round = 0usize;
        while results.len() < limit && round < 80 {
            for (b_idx, bank) in BANKS.iter().enumerate() {
                let pool: Vec<(&'static str, &str)> = bank
                    .female
                    .iter()
                    .map(|&s| ("F", s))
                    .chain(bank.male.iter().map(|&s| ("M", s)))
                    .chain(bank.neutral.iter().map(|&s| ("N", s)))
                    .filter(|(g, _)| want_gender.as_deref().map(|w| w == *g).unwrap_or(true))
                    .collect();
                if pool.is_empty() {
                    continue;
                }
                let p_idx = (round * 7 + seed * 11 + b_idx * 5) % pool.len();
                let (g_code, raw_f) = pool[p_idx];
                let s_idx = (round * 19 + seed * 23 + b_idx * 13) % bank.surnames.len();
                let first = clean_cap(raw_f);
                let surname = clean_cap(bank.surnames[s_idx]);
                results.push(CharacterNameEntry {
                    full_name: format!("{} {}", first, surname),
                    first_name: first,
                    surname,
                    gender: g_code,
                    origin: bank.origin,
                });
                if results.len() >= limit {
                    break;
                }
            }
            round += 1;
        }
    }

    NameSearchResponse {
        total_database_combinations: total_combinations(),
        origins: available_origins(),
        results,
    }
}
